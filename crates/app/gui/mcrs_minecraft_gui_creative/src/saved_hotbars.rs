use core::array;
#[cfg(not(target_family = "wasm"))]
use std::io::Cursor;
#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};

use bevy::app::{App, First, Plugin};
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Res, ResMut};
use bevy::log::error;
use bevy::prelude::Resource;
#[cfg(not(target_family = "wasm"))]
use bevy::tasks::{IoTaskPool, Task, block_on, futures};
use mcrs_minecraft_creative_report::CreativeReport;
use mcrs_minecraft_inventory_input::{GridSlotAccess, HotbarSlotWrite};
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::CreativeSlotLock;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::read_saved_optional;
use mcrs_minecraft_item_stack_saved::read_saved_patch;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_saved::write_saved_optional;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::MAX_DEPTH;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_nbt::Nbt;
#[cfg(not(target_family = "wasm"))]
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::Text;

use crate::loaded_creative_report::LoadedCreativeReport;

pub const HOTBAR_SLOTS: usize = 9;
pub(crate) const SAVED_HOTBAR_COUNT: usize = 9;
pub(crate) const SAVED_HOTBAR_SLOTS: usize = SAVED_HOTBAR_COUNT * HOTBAR_SLOTS;

type HotbarRows = [[NbtTag; HOTBAR_SLOTS]; SAVED_HOTBAR_COUNT];

#[cfg(not(target_family = "wasm"))]
const DATA_VERSION_KEY: &str = "DataVersion";
#[cfg(not(target_family = "wasm"))]
const ROW_KEYS: [&str; SAVED_HOTBAR_COUNT] = ["0", "1", "2", "3", "4", "5", "6", "7", "8"];
const HOTBAR_KEYS: [&str; HOTBAR_SLOTS] = [
    "key.hotbar.1",
    "key.hotbar.2",
    "key.hotbar.3",
    "key.hotbar.4",
    "key.hotbar.5",
    "key.hotbar.6",
    "key.hotbar.7",
    "key.hotbar.8",
    "key.hotbar.9",
];
const SAVE_ACTIVATOR_KEY: &str = "key.saveToolbarActivator";
const HOTBAR_INFO_KEY: &str = "inventory.hotbarInfo";
const VANILLA_FEATURE: ResourceLocation<'static> = rl!("minecraft:vanilla");

#[must_use]
pub fn hotbar_key_name(slot: usize) -> Option<&'static str> {
    HOTBAR_KEYS.get(slot).copied()
}

pub struct SavedHotbarsPlugin;

impl Plugin for SavedHotbarsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SavedHotbars>()
            .add_systems(First, poll_saved_hotbars_io.run_if(saved_hotbars_io_active));
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn saved_hotbars_io_active(saved: Res<SavedHotbars>) -> bool {
    saved.has_pending_io()
}

fn poll_saved_hotbars_io(mut saved: ResMut<SavedHotbars>) {
    saved.poll_io();
}

enum LoadState {
    #[cfg(not(target_family = "wasm"))]
    Unloaded,
    #[cfg(not(target_family = "wasm"))]
    Loading(Task<Option<Box<HotbarRows>>>),
    Loaded,
}

#[derive(Resource)]
pub struct SavedHotbars {
    rows: HotbarRows,
    load_state: LoadState,
    revision: u64,
    #[cfg(not(target_family = "wasm"))]
    path: Option<PathBuf>,
    #[cfg(not(target_family = "wasm"))]
    writing: Option<Task<()>>,
    #[cfg(not(target_family = "wasm"))]
    pending_write: Option<Vec<u8>>,
}

impl Default for SavedHotbars {
    fn default() -> Self {
        Self {
            rows: empty_rows(),
            load_state: LoadState::Loaded,
            revision: 0,
            #[cfg(not(target_family = "wasm"))]
            path: None,
            #[cfg(not(target_family = "wasm"))]
            writing: None,
            #[cfg(not(target_family = "wasm"))]
            pending_write: None,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl Drop for SavedHotbars {
    fn drop(&mut self) {
        if let Some(task) = self.writing.take() {
            block_on(task);
        }
        if let (Some(bytes), Some(path)) = (self.pending_write.take(), self.path.as_ref()) {
            write_hotbar_file(path, &bytes);
        }
    }
}

impl SavedHotbars {
    #[cfg(not(target_family = "wasm"))]
    #[must_use]
    pub fn with_path(path: PathBuf) -> Self {
        Self {
            rows: empty_rows(),
            load_state: LoadState::Unloaded,
            revision: 0,
            path: Some(path),
            writing: None,
            pending_write: None,
        }
    }

    #[must_use]
    pub fn is_loaded(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            matches!(self.load_state, LoadState::Loaded)
        }
        #[cfg(target_family = "wasm")]
        {
            true
        }
    }

    #[must_use]
    pub(crate) fn needs_load(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            matches!(self.load_state, LoadState::Unloaded)
        }
        #[cfg(target_family = "wasm")]
        {
            false
        }
    }

    #[must_use]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    fn has_pending_io(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        {
            matches!(self.load_state, LoadState::Loading(_)) || self.writing.is_some()
        }
        #[cfg(target_family = "wasm")]
        {
            false
        }
    }

    pub fn start_load(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            if !matches!(self.load_state, LoadState::Unloaded) {
                return;
            }
            if let Some(path) = &self.path {
                let path = path.clone();
                self.load_state = LoadState::Loading(
                    IoTaskPool::get().spawn(async move { read_hotbar_file(&path) }),
                );
            } else {
                self.load_state = LoadState::Loaded;
            }
        }
    }

    fn poll_io(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            if let LoadState::Loading(task) = &mut self.load_state
                && let Some(loaded) = futures::check_ready(task)
            {
                if let Some(rows) = loaded {
                    self.rows = *rows;
                }
                self.load_state = LoadState::Loaded;
                self.revision = self.revision.wrapping_add(1);
            }
            if let Some(task) = &mut self.writing
                && futures::check_ready(task).is_some()
            {
                self.writing = match (self.pending_write.take(), &self.path) {
                    (Some(bytes), Some(path)) => Some(spawn_write(path.clone(), bytes)),
                    _ => None,
                };
            }
        }
    }

    pub fn save_row(
        &mut self,
        index: usize,
        stacks: &[Option<ItemStack>; HOTBAR_SLOTS],
        registries: &Registries,
        items: &ItemTable,
    ) {
        if !self.is_loaded() {
            return;
        }
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        let names = RegistryNames::new(registries, items);
        *row = array::from_fn(|slot| {
            encode_saved_element(stacks.get(slot).and_then(Option::as_ref), &names)
        });
        self.revision = self.revision.wrapping_add(1);
        #[cfg(not(target_family = "wasm"))]
        if let Some(path) = &self.path {
            match encode_nbt(&self.rows) {
                Ok(bytes) => {
                    if self.writing.is_some() {
                        self.pending_write = Some(bytes);
                    } else {
                        self.writing = Some(spawn_write(path.clone(), bytes));
                    }
                }
                Err(error) => {
                    error!(path = %path.display(), %error, "cannot encode hotbar.nbt");
                }
            }
        }
    }

    #[must_use]
    pub fn decode_row(
        &self,
        index: usize,
        registries: &Registries,
        items: &ItemTable,
        report: Option<&LoadedCreativeReport>,
        enabled_features: &[ResourceLocationBuf],
    ) -> [HotbarSlotWrite; HOTBAR_SLOTS] {
        let Some(row) = self.rows.get(index) else {
            return array::from_fn(|_| HotbarSlotWrite::Skip);
        };
        let names = RegistryNames::new(registries, items);
        let report = report.and_then(|loaded| loaded.0.as_ref());
        array::from_fn(|slot| {
            let stack = row
                .get(slot)
                .and_then(|tag| decode_saved_element(tag, &names, items));
            match stack {
                Some(stack) if !is_stack_enabled(&stack, &names, report, enabled_features) => {
                    HotbarSlotWrite::Skip
                }
                stack => HotbarSlotWrite::Set(stack),
            }
        })
    }

    #[must_use]
    pub(crate) fn tab_stacks(
        &self,
        registries: &Registries,
        items: &ItemTable,
    ) -> Box<[Option<ItemStack>; SAVED_HOTBAR_SLOTS]> {
        let names = RegistryNames::new(registries, items);
        let mut stacks: Box<[Option<ItemStack>; SAVED_HOTBAR_SLOTS]> =
            Box::new(array::from_fn(|_| None));
        for (row_index, row) in self.rows.iter().enumerate() {
            let base = row_index * HOTBAR_SLOTS;
            if row.iter().all(is_empty_compound) {
                if let Some(slot) = stacks.get_mut(base + row_index) {
                    *slot = placeholder_paper(row_index, &names, items);
                }
            } else {
                for (slot_index, tag) in row.iter().enumerate() {
                    if let Some(slot) = stacks.get_mut(base + slot_index) {
                        *slot = decode_saved_element(tag, &names, items);
                    }
                }
            }
        }
        stacks
    }
}

#[cfg(not(target_family = "wasm"))]
fn read_hotbar_file(path: &Path) -> Option<Box<HotbarRows>> {
    match std::fs::read(path) {
        Ok(bytes) => Some(Box::new(decode_nbt(&bytes))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            error!(path = %path.display(), %error, "cannot read hotbar.nbt");
            None
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn write_hotbar_file(path: &Path, bytes: &[u8]) {
    if let Err(error) = mcrs_atomic_file::write_atomic(path, bytes) {
        error!(path = %path.display(), %error, "cannot write hotbar.nbt");
    }
}

#[cfg(not(target_family = "wasm"))]
fn spawn_write(path: PathBuf, bytes: Vec<u8>) -> Task<()> {
    IoTaskPool::get().spawn(async move {
        write_hotbar_file(&path, &bytes);
    })
}

fn empty_compound() -> NbtTag {
    NbtTag::Compound(NbtCompound::new())
}

fn empty_row() -> [NbtTag; HOTBAR_SLOTS] {
    array::from_fn(|_| empty_compound())
}

fn empty_rows() -> HotbarRows {
    array::from_fn(|_| empty_row())
}

fn is_empty_compound(tag: &NbtTag) -> bool {
    matches!(tag, NbtTag::Compound(compound) if compound.is_empty())
}

#[cfg(not(target_family = "wasm"))]
fn decode_nbt(bytes: &[u8]) -> HotbarRows {
    let mut reader = NbtReadHelper::new(Cursor::new(bytes));
    let nbt = match Nbt::read(&mut reader) {
        Ok(nbt) => nbt,
        Err(error) => {
            error!(%error, "hotbar.nbt is not valid NBT");
            return empty_rows();
        }
    };
    array::from_fn(|row_index| {
        let Some(key) = ROW_KEYS.get(row_index).copied() else {
            return empty_row();
        };
        let Some(tag) = nbt.root_tag.get(key) else {
            error!(row = row_index, "saved hotbar is missing from hotbar.nbt");
            return empty_row();
        };
        let NbtTag::List(elements) = tag else {
            error!(
                row = row_index,
                "saved hotbar entry in hotbar.nbt is not a list"
            );
            return empty_row();
        };
        if elements.len() < HOTBAR_SLOTS {
            error!(
                row = row_index,
                count = elements.len(),
                "saved hotbar in hotbar.nbt has fewer than 9 elements"
            );
            return empty_row();
        }
        if elements.len() > HOTBAR_SLOTS {
            error!(
                row = row_index,
                count = elements.len(),
                "saved hotbar in hotbar.nbt has more than 9 elements"
            );
        }
        array::from_fn(|slot| elements.get(slot).cloned().unwrap_or_else(empty_compound))
    })
}

#[cfg(not(target_family = "wasm"))]
fn encode_nbt(rows: &HotbarRows) -> Result<Vec<u8>, mcrs_minecraft_nbt::Error> {
    let mut root = NbtCompound::new();
    root.put_int(DATA_VERSION_KEY, mcrs_minecraft_core::VERSION.world_version);
    for (key, row) in ROW_KEYS.into_iter().zip(rows.iter()) {
        root.put_list(key, row.to_vec());
    }
    if root.depth(MAX_DEPTH) > MAX_DEPTH {
        return Err(mcrs_minecraft_nbt::Error::TooDeep);
    }
    Nbt::new(String::new(), root)
        .write()
        .map(|bytes| bytes.to_vec())
}

fn decode_saved_element(
    tag: &NbtTag,
    names: &RegistryNames<'_>,
    items: &ItemTable,
) -> Option<ItemStack> {
    let NbtTag::Compound(compound) = tag else {
        error!("saved hotbar element is not a compound tag");
        return None;
    };
    match read_saved_optional(compound, names) {
        Ok(Some(template)) => Some(ItemStack::normalize(template, items)),
        Ok(None) => None,
        Err(error) => decode_partial_patch(compound, names, items, error),
    }
}

fn decode_partial_patch(
    compound: &NbtCompound,
    names: &RegistryNames<'_>,
    items: &ItemTable,
    error: mcrs_minecraft_item_stack::SavedError,
) -> Option<ItemStack> {
    let Some(NbtTag::Compound(patch_compound)) = compound.get("components") else {
        error!(?error, "saved hotbar stack does not decode");
        return None;
    };
    if compound.depth(MAX_DEPTH) > MAX_DEPTH {
        error!(?error, "saved hotbar stack exceeds maximum NBT depth");
        return None;
    }
    let base: NbtCompound = compound
        .child_tags
        .iter()
        .filter(|(key, _)| key != "components")
        .cloned()
        .collect();
    let Ok(mut template) = read_saved(&base, names) else {
        error!(?error, "saved hotbar stack does not decode");
        return None;
    };
    let mut seen: Vec<(PatchKeyKind, ResourceLocationBuf)> =
        Vec::with_capacity(patch_compound.child_tags.len());
    for (key, value) in &patch_compound.child_tags {
        let Some(parsed_key) = parse_patch_key(key) else {
            error!(key, "saved hotbar component key is invalid");
            continue;
        };
        if seen.contains(&parsed_key) {
            error!(key, "repeated component key in saved hotbar stack");
            continue;
        }
        seen.push(parsed_key);
        let mut single = NbtCompound::new();
        single.put(key, value.clone());
        match read_saved_patch(&single, names) {
            Ok(patch) => {
                for entry in &patch {
                    template.put_entry(entry.clone());
                }
            }
            Err(entry_error) => {
                error!(key, error = ?entry_error, "saved hotbar component does not decode");
            }
        }
    }
    Some(ItemStack::normalize(template, items))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PatchKeyKind {
    Value,
    Removal,
}

fn parse_patch_key(key: &str) -> Option<(PatchKeyKind, ResourceLocationBuf)> {
    let (kind, name) = match key.strip_prefix('!') {
        Some(name) => (PatchKeyKind::Removal, name),
        None => (PatchKeyKind::Value, key),
    };
    let name = ResourceLocation::read(name).ok()?.to_buf();
    Some((kind, name))
}

const MAX_SAVED_ELEMENT_DEPTH: u32 = MAX_DEPTH - 2;

fn encode_saved_element(stack: Option<&ItemStack>, names: &RegistryNames<'_>) -> NbtTag {
    let Some(stack) = stack else {
        return empty_compound();
    };
    match write_saved_optional(Some(stack.as_template()), names) {
        Ok(compound) if compound.depth(MAX_SAVED_ELEMENT_DEPTH) <= MAX_SAVED_ELEMENT_DEPTH => {
            NbtTag::Compound(compound)
        }
        Ok(_) => {
            error!("saved hotbar stack exceeds file NBT depth limit");
            encode_partial_stack(stack, names)
        }
        Err(error) => {
            error!(?error, "saved hotbar stack does not encode");
            encode_partial_stack(stack, names)
        }
    }
}

fn encode_partial_stack(stack: &ItemStack, names: &RegistryNames<'_>) -> NbtTag {
    let mut partial = ItemTemplate::new(stack.kind(), stack.count());
    let Ok(base) = write_saved(&partial, names) else {
        return empty_compound();
    };
    if base.depth(MAX_SAVED_ELEMENT_DEPTH) > MAX_SAVED_ELEMENT_DEPTH {
        return empty_compound();
    }
    for entry in stack.patch() {
        let mut probe = ItemTemplate::new(stack.kind(), stack.count());
        probe.put_entry(entry.clone());
        if let Ok(compound) = write_saved(&probe, names)
            && compound.depth(MAX_SAVED_ELEMENT_DEPTH) <= MAX_SAVED_ELEMENT_DEPTH
        {
            partial.put_entry(entry.clone());
        }
    }
    match write_saved(&partial, names) {
        Ok(compound) if compound.depth(MAX_SAVED_ELEMENT_DEPTH) <= MAX_SAVED_ELEMENT_DEPTH => {
            NbtTag::Compound(compound)
        }
        _ => empty_compound(),
    }
}

pub(crate) fn grid_slot_access(
    stack: &ItemStack,
    registries: &Registries,
    items: &ItemTable,
    report: Option<&LoadedCreativeReport>,
) -> GridSlotAccess {
    let names = RegistryNames::new(registries, items);
    let report = report.and_then(|loaded| loaded.0.as_ref());
    if is_stack_enabled_by(stack, &names, report, |flag| flag == VANILLA_FEATURE) {
        GridSlotAccess::Open
    } else {
        GridSlotAccess::Disabled
    }
}

fn is_stack_enabled(
    stack: &ItemStack,
    names: &RegistryNames<'_>,
    report: Option<&CreativeReport>,
    enabled_features: &[ResourceLocationBuf],
) -> bool {
    is_stack_enabled_by(stack, names, report, |flag| {
        enabled_features.iter().any(|enabled| *enabled == flag)
    })
}

fn is_stack_enabled_by(
    stack: &ItemStack,
    names: &RegistryNames<'_>,
    report: Option<&CreativeReport>,
    mut enabled: impl FnMut(ResourceLocation<'_>) -> bool,
) -> bool {
    let Some(item) = names.name(NameTable::Item, stack.kind().0) else {
        return false;
    };
    match report {
        Some(report) => report.item_features(item).all(&mut enabled),
        None => enabled(VANILLA_FEATURE),
    }
}

fn placeholder_paper(
    row: usize,
    names: &RegistryNames<'_>,
    items: &ItemTable,
) -> Option<ItemStack> {
    let hotbar_key = hotbar_key_name(row)?;
    let name: Text = Text::translate(
        HOTBAR_INFO_KEY,
        [Text::keybind(SAVE_ACTIVATOR_KEY), Text::keybind(hotbar_key)],
    );
    let name_tag = to_nbt_tag(&name).ok()?;
    let mut components = NbtCompound::new();
    components.put("minecraft:item_name", name_tag);
    let mut saved = NbtCompound::new();
    saved.put_string("id", String::from("minecraft:paper"));
    saved.put_int("count", 1);
    saved.put_component("components", components);
    let mut template = read_saved(&saved, names).ok()?;
    template.put_entry(CreativeSlotLock::patch_entry());
    Some(ItemStack::normalize(template, items))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use bevy::app::TaskPoolPlugin;
    use mcrs_minecraft_gui_fixtures::gui_test_assets::{TABLE, corpus_language};
    use mcrs_minecraft_item_shape::Holds;
    use mcrs_minecraft_item_stack::{Count, Kind, MaxStackSize, PatchEntry, UndecodedValue};
    use mcrs_minecraft_item_table::StackWithTable;
    use mcrs_minecraft_registry_fixtures::test_registries;

    use super::*;

    fn stack(item: &str, count: u8) -> ItemStack {
        let id = TABLE
            .id(NameTable::Item, ResourceLocation::read(item).unwrap())
            .unwrap();
        ItemStack::new(Kind(id), Count::new(count).unwrap())
    }

    fn named_stack(item: &str, count: u8, name: &str) -> ItemStack {
        let names = RegistryNames::new(test_registries(), &TABLE);
        let text: Text = Text::text(name.to_owned());
        let mut components = NbtCompound::new();
        components.put("minecraft:custom_name", to_nbt_tag(&text).unwrap());
        let mut saved = NbtCompound::new();
        saved.put_string("id", String::from(item));
        saved.put_int("count", i32::from(count));
        saved.put_component("components", components);
        ItemStack::normalize(read_saved(&saved, &names).unwrap(), &*TABLE)
    }

    #[cfg(not(target_family = "wasm"))]
    fn temp_hotbar_path(tag: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("mcrs-hotbar-{tag}-{}-{id}", std::process::id()))
            .join("hotbar.nbt")
    }

    #[cfg(not(target_family = "wasm"))]
    fn poll_until_idle(app: &mut App, saved_check: impl Fn(&SavedHotbars) -> bool) {
        for _ in 0..100_000 {
            app.update();
            if saved_check(app.world().resource::<SavedHotbars>()) {
                return;
            }
            std::thread::yield_now();
        }
        panic!("saved hotbars async IO did not finish");
    }

    #[cfg(not(target_family = "wasm"))]
    fn base_rows() -> HotbarRows {
        let mut rows = empty_rows();
        let names = RegistryNames::new(test_registries(), &TABLE);
        rows[0][0] = encode_saved_element(Some(&stack("minecraft:stone", 12)), &names);
        rows
    }

    #[cfg(not(target_family = "wasm"))]
    fn encode_root(root: NbtCompound) -> Vec<u8> {
        Nbt::new(String::new(), root).write().unwrap().to_vec()
    }

    #[cfg(not(target_family = "wasm"))]
    fn root_from_rows(rows: &HotbarRows) -> NbtCompound {
        let mut root = NbtCompound::new();
        root.put_int(DATA_VERSION_KEY, mcrs_minecraft_core::VERSION.world_version);
        for (key, row) in ROW_KEYS.into_iter().zip(rows.iter()) {
            root.put_list(key, row.to_vec());
        }
        root
    }

    #[test]
    fn empty_saved_hotbars_show_locked_placeholder_papers_on_the_diagonal() {
        let hotbars = SavedHotbars::default();
        let names = RegistryNames::new(test_registries(), &TABLE);
        let stacks = hotbars.tab_stacks(test_registries(), &TABLE);
        let language = corpus_language();
        let paper_id = TABLE.id(NameTable::Item, rl!("minecraft:paper")).unwrap();
        for row in 0..SAVED_HOTBAR_COUNT {
            for col in 0..HOTBAR_SLOTS {
                let slot = stacks[row * HOTBAR_SLOTS + col].as_ref();
                if col == row {
                    let paper = slot.expect("diagonal slot holds placeholder paper");
                    assert_eq!(paper.kind(), Kind(paper_id));
                    assert_eq!(paper.count().get(), 1);
                    let lock: Option<CreativeSlotLock> =
                        Holds::get(&StackWithTable::new(paper, &*TABLE));
                    assert!(lock.is_some(), "placeholder paper has creative_slot_lock");
                    let expected_name: Text = Text::translate(
                        HOTBAR_INFO_KEY,
                        [
                            Text::keybind(SAVE_ACTIVATOR_KEY),
                            Text::keybind(hotbar_key_name(row).unwrap()),
                        ],
                    );
                    let saved = write_saved(paper.as_template(), &names).unwrap();
                    let Some(NbtTag::Compound(components)) = saved.get("components") else {
                        panic!("placeholder paper writes components");
                    };
                    assert_eq!(
                        components.get("minecraft:item_name"),
                        Some(&to_nbt_tag(&expected_name).unwrap())
                    );
                    assert_eq!(
                        components.get("minecraft:creative_slot_lock"),
                        None,
                        "creative_slot_lock is non-persistent and omitted on save"
                    );
                    assert_eq!(
                        language.plain_text(&expected_name),
                        format!("Save hotbar with C + {}", row + 1)
                    );
                } else {
                    assert!(slot.is_none(), "off-diagonal slot ({row}, {col}) is empty");
                }
            }
        }
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn hotbar_nbt_round_trips_named_root_and_preserves_counts() {
        let mut hotbars = SavedHotbars::default();
        let mut row0: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        row0[0] = Some(stack("minecraft:stone", 37));
        row0[8] = Some(stack("minecraft:diamond_sword", 1));
        hotbars.save_row(0, &row0, test_registries(), &TABLE);

        let bytes = encode_nbt(&hotbars.rows).unwrap();
        assert_eq!(&bytes[..3], &[0x0A, 0x00, 0x00]);
        let mut reader = NbtReadHelper::new(Cursor::new(bytes.as_slice()));
        let parsed = Nbt::read(&mut reader).unwrap();
        assert_eq!(parsed.name, "");
        assert_eq!(
            parsed.root_tag.get_int(DATA_VERSION_KEY),
            Some(mcrs_minecraft_core::VERSION.world_version)
        );
        for key in ROW_KEYS {
            let Some(NbtTag::List(entries)) = parsed.root_tag.get(key) else {
                panic!("row {key} is a list");
            };
            assert_eq!(entries.len(), HOTBAR_SLOTS);
            assert!(entries.iter().all(|tag| matches!(tag, NbtTag::Compound(_))));
        }

        let decoded_rows = decode_nbt(&bytes);
        assert_eq!(decoded_rows, hotbars.rows);

        let restored = SavedHotbars {
            rows: decoded_rows,
            load_state: LoadState::Loaded,
            revision: 1,
            path: None,
            writing: None,
            pending_write: None,
        };
        let enabled = [VANILLA_FEATURE.to_buf()];
        let loaded = restored.decode_row(0, test_registries(), &TABLE, None, &enabled);
        let expected: [HotbarSlotWrite; HOTBAR_SLOTS] =
            array::from_fn(|slot| HotbarSlotWrite::Set(row0[slot].clone()));
        assert_eq!(loaded, expected);
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn async_io_task_pool_round_trips_hotbar_file_on_disk() {
        let path = temp_hotbar_path("roundtrip");
        let dir = path.parent().unwrap().to_path_buf();
        let mut row2: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        row2[0] = Some(stack("minecraft:stone", 37));
        row2[4] = Some(named_stack("minecraft:paper", 3, "Keep"));

        let mut writer_app = App::new();
        writer_app
            .add_plugins((TaskPoolPlugin::default(), SavedHotbarsPlugin))
            .insert_resource(SavedHotbars::with_path(path.clone()));
        writer_app
            .world_mut()
            .resource_mut::<SavedHotbars>()
            .start_load();
        poll_until_idle(&mut writer_app, SavedHotbars::is_loaded);
        writer_app
            .world_mut()
            .resource_mut::<SavedHotbars>()
            .save_row(2, &row2, test_registries(), &TABLE);
        poll_until_idle(&mut writer_app, |saved| !saved.has_pending_io());
        let saved_bytes = std::fs::read(&path).unwrap();
        assert_eq!(&saved_bytes[..3], &[0x0A, 0x00, 0x00]);
        drop(writer_app);

        let mut reader_app = App::new();
        reader_app
            .add_plugins((TaskPoolPlugin::default(), SavedHotbarsPlugin))
            .insert_resource(SavedHotbars::with_path(path));
        reader_app
            .world_mut()
            .resource_mut::<SavedHotbars>()
            .start_load();
        poll_until_idle(&mut reader_app, SavedHotbars::is_loaded);

        let enabled = [VANILLA_FEATURE.to_buf()];
        let loaded = reader_app.world().resource::<SavedHotbars>().decode_row(
            2,
            test_registries(),
            &TABLE,
            None,
            &enabled,
        );
        let expected: [HotbarSlotWrite; HOTBAR_SLOTS] =
            array::from_fn(|slot| HotbarSlotWrite::Set(row2[slot].clone()));
        assert_eq!(loaded, expected);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn rapid_sequential_saves_coalesce_and_flush_on_drop() {
        let path = temp_hotbar_path("drop-flush");
        let dir = path.parent().unwrap().to_path_buf();
        let mut first: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        first[0] = Some(stack("minecraft:stone", 11));
        let mut second: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        second[0] = Some(stack("minecraft:dirt", 22));

        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), SavedHotbarsPlugin))
            .insert_resource(SavedHotbars::with_path(path.clone()));
        app.world_mut().resource_mut::<SavedHotbars>().start_load();
        poll_until_idle(&mut app, SavedHotbars::is_loaded);
        {
            let mut saved = app.world_mut().resource_mut::<SavedHotbars>();
            saved.save_row(0, &first, test_registries(), &TABLE);
            saved.save_row(0, &second, test_registries(), &TABLE);
        }
        drop(app);

        let names = RegistryNames::new(test_registries(), &TABLE);
        let decoded = decode_nbt(&std::fs::read(&path).unwrap());
        assert_eq!(
            decoded[0][0],
            encode_saved_element(second[0].as_ref(), &names)
        );

        let mut third_rows = empty_rows();
        third_rows[0][0] = encode_saved_element(Some(&stack("minecraft:oak_planks", 33)), &names);
        let queued = encode_nbt(&third_rows).unwrap();
        let mut app = App::new();
        app.add_plugins(TaskPoolPlugin::default());
        let mut saved = SavedHotbars::with_path(path.clone());
        saved.load_state = LoadState::Loaded;
        saved.writing = Some(IoTaskPool::get().spawn(async {}));
        saved.pending_write = Some(queued);
        drop(saved);
        drop(app);

        let decoded = decode_nbt(&std::fs::read(&path).unwrap());
        assert_eq!(decoded[0][0], third_rows[0][0]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn non_empty_root_name_is_ignored_and_exact_depth_limit_is_enforced() {
        let base = base_rows();
        let named_root = Nbt::new(String::from("hotbar"), root_from_rows(&base))
            .write()
            .unwrap();
        assert_eq!(decode_nbt(&named_root), base);

        let nested = |extra: u32| {
            let mut inner = NbtCompound::new();
            for _ in 0..extra {
                let mut outer = NbtCompound::new();
                outer.put_component("a", inner);
                inner = outer;
            }
            let mut rows = empty_rows();
            rows[0][0] = NbtTag::Compound(inner);
            rows
        };

        let at_limit = nested(MAX_DEPTH - 3);
        assert!(encode_nbt(&at_limit).is_ok());
        let at_limit_bytes = encode_root(root_from_rows(&at_limit));
        assert_eq!(decode_nbt(&at_limit_bytes), at_limit);

        let over_limit = nested(MAX_DEPTH - 2);
        assert!(matches!(
            encode_nbt(&over_limit),
            Err(mcrs_minecraft_nbt::Error::TooDeep)
        ));
        let over_limit_bytes = encode_root(root_from_rows(&over_limit));
        assert_eq!(decode_nbt(&over_limit_bytes), empty_rows());
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn corrupt_and_malformed_hotbar_files_fall_back_safely() {
        let missing = temp_hotbar_path("missing");
        assert_eq!(read_hotbar_file(&missing), None);

        let empty = empty_rows();
        assert_eq!(decode_nbt(&[0x0A, 0x00]), empty);
        assert_eq!(decode_nbt(&[0x03, 0x00, 0x00, 0, 0, 0, 1]), empty);

        let mut deep = Vec::with_capacity((MAX_DEPTH as usize + 1) * 4);
        for _ in 0..=MAX_DEPTH {
            deep.extend_from_slice(&[0x0A, 0x00, 0x00]);
        }
        deep.resize(deep.len() + MAX_DEPTH as usize + 1, 0x00);
        assert_eq!(decode_nbt(&deep), empty);

        let base = base_rows();
        let mut short_root = root_from_rows(&base);
        short_root.put_list("1", vec![empty_compound(); 8]);
        let decoded_short = decode_nbt(&encode_root(short_root));
        assert_eq!(decoded_short[0], base[0]);
        assert_eq!(decoded_short[1], empty_row());

        let mut long_root = root_from_rows(&base);
        let mut long_row = base[0].to_vec();
        long_row.push(base[0][0].clone());
        long_root.put_list("2", long_row);
        let decoded_long = decode_nbt(&encode_root(long_root));
        assert_eq!(decoded_long[0], base[0]);
        assert_eq!(decoded_long[2], base[0]);

        let mut partial_root = root_from_rows(&base);
        partial_root.child_tags.retain(|(key, _)| key != "3");
        partial_root.put_int("4", 99);
        let decoded_partial = decode_nbt(&encode_root(partial_root));
        assert_eq!(decoded_partial[0], base[0]);
        assert_eq!(decoded_partial[3], empty_row());
        assert_eq!(decoded_partial[4], empty_row());
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn saving_one_row_preserves_other_rows_verbatim_and_invalid_element_hides_placeholder() {
        let mut unknown = NbtCompound::new();
        unknown.put_string("id", String::from("minecraft:nonexistent_mod_item"));
        unknown.put_int("count", 5);
        let mut rows = empty_rows();
        rows[1][0] = NbtTag::Compound(unknown.clone());
        rows[2][0] = NbtTag::Int(42);
        let mut hotbars = SavedHotbars {
            rows: rows.clone(),
            load_state: LoadState::Loaded,
            revision: 0,
            path: None,
            writing: None,
            pending_write: None,
        };

        let mut row0: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        row0[0] = Some(stack("minecraft:stone", 37));
        hotbars.save_row(0, &row0, test_registries(), &TABLE);

        let bytes = encode_nbt(&hotbars.rows).unwrap();
        let reloaded = decode_nbt(&bytes);
        assert_eq!(reloaded[1], rows[1]);
        assert_eq!(reloaded[2], rows[2]);

        let tabs = hotbars.tab_stacks(test_registries(), &TABLE);
        assert_eq!(
            tabs[HOTBAR_SLOTS..HOTBAR_SLOTS * 2],
            [const { None }; HOTBAR_SLOTS]
        );
        assert_eq!(
            tabs[HOTBAR_SLOTS * 2..HOTBAR_SLOTS * 3],
            [const { None }; HOTBAR_SLOTS]
        );
        assert!(tabs[HOTBAR_SLOTS * 3 + 3].is_some());
    }

    #[test]
    fn all_empty_save_overwrites_row_and_restores_placeholder_paper() {
        let mut hotbars = SavedHotbars::default();
        let mut filled: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        filled[0] = Some(stack("minecraft:stone", 12));
        hotbars.save_row(0, &filled, test_registries(), &TABLE);
        let filled_tabs = hotbars.tab_stacks(test_registries(), &TABLE);
        assert_eq!(filled_tabs[0], filled[0]);
        assert_eq!(filled_tabs[1], None);

        let empty: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        hotbars.save_row(0, &empty, test_registries(), &TABLE);
        assert_eq!(hotbars.rows[0], empty_row());
        let restored_tabs = hotbars.tab_stacks(test_registries(), &TABLE);
        let paper = restored_tabs[0]
            .as_ref()
            .expect("placeholder paper returns");
        let paper_id = TABLE.id(NameTable::Item, rl!("minecraft:paper")).unwrap();
        assert_eq!(paper.kind(), Kind(paper_id));
        let lock: Option<CreativeSlotLock> = Holds::get(&StackWithTable::new(paper, &*TABLE));
        assert!(lock.is_some());
    }

    #[test]
    fn partial_patch_decode_and_encode_keep_valid_entries() {
        let names = RegistryNames::new(test_registries(), &TABLE);
        let mut components = NbtCompound::new();
        let kept_text: Text = Text::text("Kept");
        let duplicate_text: Text = Text::text("Duplicate");
        let custom_name = to_nbt_tag(&kept_text).unwrap();
        components.put("minecraft:custom_name", custom_name.clone());
        components.put("minecraft:max_stack_size", NbtTag::Int(999));
        components.child_tags.push((
            String::from("minecraft:custom_name"),
            to_nbt_tag(&duplicate_text).unwrap(),
        ));
        components.put("minecraft:creative_slot_lock", empty_compound());
        let mut saved = NbtCompound::new();
        saved.put_string("id", String::from("minecraft:stone"));
        saved.put_int("count", 5);
        saved.put_component("components", components);

        let decoded = decode_saved_element(&NbtTag::Compound(saved), &names, &TABLE).unwrap();
        let expected = named_stack("minecraft:stone", 5, "Kept");
        assert_eq!(decoded, expected);

        let broken = ItemStack::normalize(
            expected
                .clone()
                .into_template()
                .with_entry(CreativeSlotLock::patch_entry())
                .with_entry(PatchEntry::Unknown(UndecodedValue {
                    name: ResourceLocationBuf::minecraft("writable_book_content").unwrap(),
                    bytes: Box::new([0xFF]),
                })),
            &*TABLE,
        );
        let encoded = encode_saved_element(Some(&broken), &names);
        let expected_encoded = encode_saved_element(Some(&expected), &names);
        assert_eq!(encoded, expected_encoded);
    }

    #[test]
    fn partial_patch_rejects_repeated_key_even_when_first_occurrence_failed() {
        let names = RegistryNames::new(test_registries(), &TABLE);
        let mut components = NbtCompound::new();
        components
            .child_tags
            .push((String::from("minecraft:max_stack_size"), NbtTag::Int(999)));
        components
            .child_tags
            .push((String::from("max_stack_size"), NbtTag::Int(32)));
        let mut saved = NbtCompound::new();
        saved.put_string("id", String::from("minecraft:stone"));
        saved.put_int("count", 5);
        saved.put_component("components", components);

        let decoded = decode_saved_element(&NbtTag::Compound(saved), &names, &TABLE).unwrap();
        let max: Option<MaxStackSize> = Holds::get(&StackWithTable::new(&decoded, &*TABLE));
        assert_eq!(MaxStackSize::capacity(max), 64);
    }

    #[test]
    fn decode_row_skips_disabled_feature_items() {
        let tabs: Vec<String> = mcrs_minecraft_creative_geometry::CreativeTab::all()
            .filter(|tab| tab.kind() == mcrs_minecraft_creative_geometry::CreativeTabKind::Items)
            .map(|tab| {
                format!(
                    r#""{}": {{ "needs_operator": false, "tab_list": [], "search_list": [] }}"#,
                    tab.id()
                )
            })
            .collect();
        let report_json = format!(
            r#"{{ "item_features": {{ "minecraft:cyan_wool": ["minecraft:vanilla", "minecraft:trade_rebalance"] }}, "tabs": {{ {} }} }}"#,
            tabs.join(", ")
        );
        let report =
            LoadedCreativeReport(Some(CreativeReport::read(report_json.as_bytes()).unwrap()));

        let mut hotbars = SavedHotbars::default();
        let mut row0: [Option<ItemStack>; HOTBAR_SLOTS] = array::from_fn(|_| None);
        row0[0] = Some(stack("minecraft:cyan_wool", 4));
        row0[1] = Some(stack("minecraft:stone", 9));
        hotbars.save_row(0, &row0, test_registries(), &TABLE);

        let vanilla_only = [VANILLA_FEATURE.to_buf()];
        let loaded_vanilla =
            hotbars.decode_row(0, test_registries(), &TABLE, Some(&report), &vanilla_only);
        assert_eq!(loaded_vanilla[0], HotbarSlotWrite::Skip);
        assert_eq!(loaded_vanilla[1], HotbarSlotWrite::Set(row0[1].clone()));
        assert_eq!(loaded_vanilla[2], HotbarSlotWrite::Set(None));

        let with_feature = [
            VANILLA_FEATURE.to_buf(),
            rl!("minecraft:trade_rebalance").to_buf(),
        ];
        let loaded_all =
            hotbars.decode_row(0, test_registries(), &TABLE, Some(&report), &with_feature);
        assert_eq!(loaded_all[0], HotbarSlotWrite::Set(row0[0].clone()));
        assert_eq!(loaded_all[1], HotbarSlotWrite::Set(row0[1].clone()));
    }
}
