use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::StackSite;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_shape_codec::SavedPlace;
use mcrs_minecraft_item_stack_wire::STACK_COMPONENTS_LEVEL;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_item_table::DefaultHistory;
use mcrs_minecraft_item_table::DefaultPatch;
use mcrs_minecraft_item_table::DefaultPatches;
use mcrs_minecraft_item_table::DefaultValue;
use mcrs_minecraft_nbt::split_wire_below;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::Entry;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HopContext;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::RegistryKeys;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::SessionState;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::entry;
use mcrs_minecraft_protocol_translation_core::{HolderId, HolderIds};

use crate::item_rules::same_key;
use crate::text::{NbtRules, Place, Refused, cooldown_group};
use mcrs_minecraft_protocol_translation_core::RepeatedIds;

#[derive(Clone, Copy, Debug)]
pub struct Defaults<'a> {
    rows: &'static [DefaultPatch],
    patches: Option<&'static DefaultPatches>,
    header: Header<'a>,
    mentioned: u128,
}

#[derive(Clone, Copy, Debug)]
enum Header<'a> {
    Unseen,
    Values(Part<'a, ()>),
    Held(Counts<'a>),
}

#[derive(Clone, Copy, Debug)]
struct Counts<'a> {
    values: Part<'a, ()>,
    removals: Part<'a, ()>,
    kept: Option<u32>,
    removed: Option<u32>,
}

impl Default for Defaults<'_> {
    fn default() -> Self {
        Self::of(None, None)
    }
}

impl<'a> Defaults<'a> {
    #[must_use]
    pub(crate) fn of(from: Option<&'static DefaultPatches>, item: Option<u32>) -> Self {
        let rows = from
            .zip(item)
            .map_or(&[][..], |(patches, id)| patches.of(id));
        Self {
            rows,
            patches: from,
            header: Header::Unseen,
            mentioned: 0,
        }
    }

    pub(crate) fn mention(&mut self, component: u32) -> Result<(), TranslateError> {
        let bit = 1u128
            .checked_shl(component)
            .ok_or(TranslateError::Internal)?;
        self.mentioned |= bit;
        Ok(())
    }

    pub(crate) fn hold(&mut self, count: Part<'a, ()>) {
        self.header = match self.header {
            Header::Unseen => Header::Values(count),
            Header::Values(values) => Header::Held(Counts {
                values,
                removals: count,
                kept: None,
                removed: None,
            }),
            held @ Header::Held(_) => held,
        };
    }

    #[must_use]
    pub(crate) fn recount(&mut self, mark: Part<'a, ()>, count: u32) -> bool {
        let Header::Held(counts) = &mut self.header else {
            return false;
        };
        if mark == counts.removals {
            counts.removed = Some(count);
            true
        } else if mark == counts.values {
            counts.kept = Some(count);
            true
        } else {
            false
        }
    }

    fn add(
        &mut self,
        editor: &mut Editor<'a, '_>,
        entry: &impl Encode,
    ) -> Result<(), TranslateError> {
        let Header::Held(counts) = &mut self.header else {
            return Err(TranslateError::Internal);
        };
        editor.insert(&counts.removals, entry)?;
        let kept = counts.kept.and_then(|kept| kept.checked_add(1));
        counts.kept = Some(kept.ok_or(TranslateError::Internal)?);
        Ok(())
    }

    fn rows<'h>(
        &self,
        holders: &'h HolderIds,
    ) -> impl Iterator<Item = (u16, Option<RowValue>)> + use<'h> {
        let (rows, mentioned, patches) = (self.rows, self.mentioned, self.patches);
        rows.iter().filter_map(move |row| {
            let component = patches?.component_id(row.component)?;
            let mentioned = 1u128
                .checked_shl(u32::from(component))
                .is_some_and(|bit| mentioned & bit != 0);
            if mentioned {
                return None;
            }
            let value = match row.value {
                DefaultValue::Remove => Some(None),
                DefaultValue::VarInt(value) => Some(Some(RowValue::VarInt(value))),
                DefaultValue::Wire(bytes) => Some(Some(RowValue::Wire(bytes))),
                DefaultValue::Holder { registry, key } => holders
                    .iter()
                    .find(|holder| holder.registry == registry && holder.key == key)
                    .and_then(|holder| holder.id.checked_add(1))
                    .map(|id| Some(RowValue::Entry(id))),
            };
            value.map(|value| (component, value))
        })
    }

    pub(crate) fn close(
        &mut self,
        editor: &mut Editor<'a, '_>,
        holders: &HolderIds,
        shapes: &ShapeTable<'_>,
        end: &Part<'a, ()>,
    ) -> Result<(), TranslateError> {
        let Header::Held(counts) = self.header else {
            return Ok(());
        };
        self.header = Header::Unseen;
        let mut sets = 0u32;
        let mut removals = 0u32;
        for (component, value) in self.rows(holders) {
            let Some(value) = value else { continue };
            editor.insert(&counts.removals, &VarInt(i32::from(component)))?;
            if matches!(value, RowValue::Entry(_)) && keyed_or_entry(shapes, component) {
                editor.insert(&counts.removals, &true)?;
            }
            match value {
                RowValue::VarInt(value) | RowValue::Entry(value) => {
                    let value = i32::try_from(value).map_err(|_| TranslateError::Internal)?;
                    editor.insert(&counts.removals, &VarInt(value))?;
                }
                RowValue::Wire(bytes) => editor.insert(&counts.removals, &RawBytes(bytes))?,
            }
            sets = sets.checked_add(1).ok_or(TranslateError::Internal)?;
        }
        for (component, _) in self.rows(holders).filter(|(_, value)| value.is_none()) {
            editor.insert(end, &VarInt(i32::from(component)))?;
            removals = removals.checked_add(1).ok_or(TranslateError::Internal)?;
        }
        let recounted = counts.kept.is_some() || counts.removed.is_some();
        if sets == 0 && removals == 0 && !recounted {
            return Ok(());
        }
        let removed = counts.removed.unwrap_or(0).saturating_add(removals);
        editor.recount(&counts.removals, removed)?;
        let kept = counts.kept.unwrap_or(0).saturating_add(sets);
        editor.recount(&counts.values, kept)
    }
}

#[derive(Clone, Copy)]
enum RowValue {
    VarInt(u32),
    Entry(u32),
    Wire(&'static [u8]),
}

fn keyed_or_entry(shapes: &ShapeTable<'_>, component: u16) -> bool {
    shapes
        .component_root(ComponentType(component))
        .and_then(|root| shapes.node(root))
        .is_some_and(|shape| matches!(shape, Shape::Choice { tag: Tag::Bool, .. }))
}

const EMPTY_STACK: u8 = 0;
const NBT_COMPOUND: u8 = 10;

pub struct Stacks<'s> {
    remaps: &'s Remaps,
    defaults: Option<&'static DefaultPatches>,
    holders: &'s HolderIds,
    keys: &'s [RegistryKeys],
    counter: &'s mut u64,
}

fn default_patches(remaps: &Remaps) -> Option<&'static DefaultPatches> {
    if remaps.direction() == Direction::Down {
        remaps.to.default_patches
    } else {
        None
    }
}

impl<'s> Stacks<'s> {
    #[must_use]
    pub fn new(remaps: &'s Remaps, holders: &'s HolderIds, counter: &'s mut u64) -> Self {
        Self {
            remaps,
            defaults: default_patches(remaps),
            holders,
            keys: &[],
            counter,
        }
    }

    #[must_use]
    pub(crate) fn with_registry_keys(mut self, keys: &'s [RegistryKeys]) -> Self {
        self.keys = keys;
        self
    }

    #[must_use]
    pub fn remaps(&self) -> &'s Remaps {
        self.remaps
    }

    #[must_use]
    pub fn holder_key(&self, registry: &str, id: u32) -> Option<&'s str> {
        self.holders
            .iter()
            .find(|holder| holder.registry == registry && holder.id == id)
            .map(|holder| holder.key)
    }

    pub fn count(&mut self, count: u64) {
        *self.counter = self.counter.saturating_add(count);
    }

    pub(crate) fn counting<'t>(&self, counter: &'t mut u64) -> Stacks<'t>
    where
        's: 't,
    {
        Stacks {
            remaps: self.remaps,
            defaults: self.defaults,
            holders: self.holders,
            keys: self.keys,
            counter,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StackForm {
    Stack,
    Template,
}

pub(crate) fn record_holders(
    session: &mut SessionState,
    hop: &HopContext,
    registry: &str,
    entries: &[Entry<'_>],
) -> Result<(), TranslateError> {
    let Some(defaults) = default_patches(&hop.down) else {
        return Ok(());
    };
    for row in defaults.rows {
        let DefaultValue::Holder {
            registry: name,
            key,
        } = row.value
        else {
            continue;
        };
        if name != registry {
            continue;
        }
        let holder_ids = &mut session.registries.writer.edit().own().holder_ids;
        holder_ids.retain(|holder| holder.registry != name || holder.key != key)?;
        let id = entries
            .iter()
            .position(|entry| entry.id == key)
            .and_then(|at| u32::try_from(at).ok());
        holder_ids.extend(id.map(|id| HolderId {
            registry: name,
            key,
            id,
        }))?;
    }
    Ok(())
}

pub(crate) fn check_source(
    stacks: &Stacks<'_>,
    editor: &Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(
        &stacks.remaps().from.stacks,
        &mut probe,
        &mut |_, _| {},
        &mut |_| {},
    )
    .map(drop)
    .map_err(TranslateError::from)
}

#[must_use]
pub(crate) fn debug_stick_node(from: &Layouts, node: NodeId) -> bool {
    from.component_id(DataComponentType::DebugStickState)
        .and_then(|component| from.stacks.component_root(ComponentType(component)))
        .and_then(|root| from.stacks.node(root))
        .is_some_and(|shape| matches!(shape, Shape::SavedNbt(inner) if *inner == node))
}

fn splice_required(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    rebuilt: &mut Vec<u8>,
    item: u32,
) -> Result<(), TranslateError> {
    let shapes = &stacks.remaps().from.stacks;
    let listed = editor.span(|e| {
        let listed = stack_part(e)?.value().0;
        for _ in 0..u32::try_from(listed).map_err(|_| malformed())? {
            let raw = stack_part(e)?.value().0;
            let component = u16::try_from(raw)
                .map(ComponentType)
                .map_err(|_| malformed())?;
            let mut rest = e.rest();
            shapes
                .check(
                    component,
                    &mut rest,
                    STACK_COMPONENTS_LEVEL.saturating_add(1),
                )
                .map_err(TranslateError::from)?;
            e.read_to(rest)?;
        }
        Ok(())
    })?;
    let mut entries = listed.bytes();
    let count = VarInt::decode(&mut entries).map_err(|_| TranslateError::Internal)?;
    rebuilt.clear();
    count
        .encode(&mut *rebuilt)
        .map_err(|_| TranslateError::Internal)?;
    let prefix = rebuilt.len();
    rebuilt.push(0);
    rebuilt.extend_from_slice(entries);
    let input = rebuilt.as_slice();
    editor.replace_source(&listed, input, |source| {
        let mut rest = input;
        let mut core = StackSplice::new(rules, stacks, source);
        core.item = Some(item);
        let walked = (rules.patch)(&mut core, &mut rest, STACK_COMPONENTS_LEVEL)
            .and_then(|()| core.settled());
        core.finish(walked, rest)?;
        let marker = input
            .get(prefix..)
            .zip(input.get(prefix.saturating_add(1)..))
            .ok_or(TranslateError::Internal)?;
        let marker = source.between(marker.0, marker.1)?;
        source.remove(&marker)
    })
}

fn stack_part<'a>(e: &mut Editor<'a, '_>) -> Result<Part<'a, VarInt>, TranslateError> {
    e.read::<VarInt>().map_err(|_| malformed())
}

fn splice_stack<'c, 'a, 'e>(
    splice: &mut StackSplice<'c, 'a, 'e>,
    form: StackForm,
    input: &mut &'a [u8],
    patch: impl FnOnce(&mut StackSplice<'c, 'a, 'e>, &mut &'a [u8]) -> Result<(), ShapeError>,
) -> Result<(), TranslateError> {
    let count = match form {
        StackForm::Stack => stack_var_int(input)?,
        StackForm::Template => 1,
    };
    let mut walked = Ok(());
    if count > 0 {
        let at = *input;
        let item = stack_var_int(input)?;
        walked = splice
            .entry(
                NameTable::Item,
                item,
                IdForm::Plain,
                Token { at, rest: input },
            )
            .map(|_| splice.set_item(item))
            .and_then(|()| match form {
                StackForm::Stack => Ok(()),
                StackForm::Template => stack_var_int(input)
                    .map(drop)
                    .map_err(|_| ShapeError::Malformed),
            })
            .and_then(|()| patch(splice, input));
    }
    splice.finish(walked, input)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CountSection {
    Values,
    Removals,
}

#[derive(Clone, Copy)]
pub struct Count<'a> {
    mark: Part<'a, ()>,
    cuts: u32,
    section: CountSection,
}

#[derive(Clone, Copy)]
struct Held<'a> {
    rest: &'a [u8],
    empty: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Mapped { source: u32, target: u32 },
    Skip(Patch),
}

#[derive(Clone, Copy)]
enum NbtForm {
    Compound,
    Occupants,
}

#[derive(Clone, Copy)]
pub struct NbtComponent {
    place: Place,
    form: NbtForm,
}

pub struct StackSplice<'c, 'a, 'e> {
    editor: &'c mut Editor<'a, 'e>,
    rules: &'c StackRules,
    remaps: &'c Remaps,
    holders: &'c HolderIds,
    keys: &'c [RegistryKeys],
    counter: &'c mut u64,
    defaults_source: Option<&'static DefaultPatches>,
    item: Option<u32>,
    defaults: Defaults<'a>,
    removal: Option<&'a [u8]>,
    predicate: Option<DataComponentPredicateType>,
    dropped: Option<Token<'a>>,
    cuts: u32,
    held: Option<Held<'a>>,
}

impl<'c, 'a, 'e> StackSplice<'c, 'a, 'e> {
    #[must_use]
    fn new(
        rules: &'c StackRules,
        stacks: &'c mut Stacks<'_>,
        editor: &'c mut Editor<'a, 'e>,
    ) -> Self {
        Self {
            editor,
            rules,
            remaps: stacks.remaps,
            holders: stacks.holders,
            keys: stacks.keys,
            counter: &mut *stacks.counter,
            defaults_source: stacks.defaults,
            item: None,
            defaults: Defaults::default(),
            removal: None,
            predicate: None,
            dropped: None,
            cuts: 0,
            held: None,
        }
    }

    #[must_use]
    pub fn direction(&self) -> Direction {
        self.remaps.direction()
    }

    #[must_use]
    pub fn component_key(&self, component: ComponentType) -> Option<DataComponentType> {
        self.remaps.from.component_type(u32::from(component.0))
    }

    #[must_use]
    pub(crate) fn predicate_key(&self, id: i32) -> Option<DataComponentPredicateType> {
        self.remaps
            .from
            .data_component_predicate_types
            .key(u32::try_from(id).ok()?)
    }

    #[must_use]
    pub fn registry_keys(&self) -> &'c [RegistryKeys] {
        self.keys
    }

    #[must_use]
    pub fn item(&self) -> Option<u32> {
        self.item
    }

    #[must_use]
    pub fn holder_id(&self, registry: &str, key: &str) -> Option<u32> {
        self.holders
            .iter()
            .find(|holder| holder.registry == registry && same_key(holder.key, key))
            .map(|holder| holder.id)
    }

    pub fn add_entry(&mut self, entry: &impl Encode) -> Result<(), ShapeError> {
        let added = self.defaults.add(self.editor, entry);
        added.map_err(|error| self.fail(error))
    }

    pub fn edit<R>(
        &mut self,
        input: &mut &'a [u8],
        rule: impl FnOnce(&mut Editor<'a, '_>) -> Result<R, TranslateError>,
    ) -> Result<R, ShapeError> {
        let edited = self
            .editor
            .read_to(input)
            .and_then(|_| rule(&mut *self.editor));
        *input = self.editor.rest();
        edited.map_err(|error| self.fail(error))
    }

    #[must_use]
    pub fn remaps(&self) -> &'c Remaps {
        self.remaps
    }

    pub fn count(&mut self, count: u64) {
        *self.counter = self.counter.saturating_add(count);
    }

    fn has_default(&self, history: &DefaultHistory, component: u32) -> bool {
        self.item.is_some_and(|item| history.has(item, component))
    }

    pub fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.editor.stash(error)
    }

    pub fn field(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<Part<'a, ()>, ShapeError> {
        self.editor
            .between(at, rest)
            .map_err(|error| self.fail(error))
    }

    pub fn replace(
        &mut self,
        at: &'a [u8],
        rest: &'a [u8],
        value: &impl Encode,
    ) -> Result<Part<'a, ()>, ShapeError> {
        let field = self.field(at, rest)?;
        let replaced = self.editor.replace(&field, value);
        replaced.map_err(|error| self.fail(error))?;
        Ok(field)
    }

    pub fn replace_changed(
        &mut self,
        at: &'a [u8],
        rest: &'a [u8],
        value: &impl Encode,
    ) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let replaced = self.editor.replace_changed(&field, value);
        replaced.map_err(|error| self.fail(error))
    }

    pub fn remove(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    pub(crate) fn remove_entry(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let entry = self.field(at, rest)?;
        let field = match self.editor.collapse(&entry) {
            Ok(field) => field,
            Err(error) => return Err(self.fail(error)),
        };
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    pub fn insert(&mut self, after: &Part<'a, ()>, value: &impl Encode) -> Result<(), ShapeError> {
        let inserted = self.editor.insert(after, value);
        inserted.map_err(|error| self.fail(error))
    }

    pub fn var_int(&mut self, value: u32) -> Result<VarInt, ShapeError> {
        i32::try_from(value)
            .map(VarInt)
            .map_err(|_| self.fail(TranslateError::Internal))
    }

    pub fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        entry(self.editor, self.remaps, table, id, form, token)
    }

    fn mention(&mut self, component: u32) -> Result<(), ShapeError> {
        self.defaults
            .mention(component)
            .map_err(|error| self.fail(error))
    }

    pub fn retarget(
        &mut self,
        source: u32,
        target: u32,
        token: Token<'a>,
    ) -> Result<(), ShapeError> {
        if target != source {
            let target = self.var_int(target)?;
            self.replace(token.at, token.rest, &target)?;
        }
        Ok(())
    }

    pub fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        let mut listed = count.at;
        let empty = VarInt::decode(&mut listed)
            .map_err(|_| self.fail(MALFORMED))?
            .0
            == 0;
        let section = match self.held {
            Some(held) if !held.empty && core::ptr::eq(held.rest, count.at) => {
                CountSection::Removals
            }
            _ => CountSection::Values,
        };
        self.held = Some(Held {
            rest: count.rest,
            empty,
        });
        let mark = self.field(count.at, count.rest)?;
        self.defaults.hold(mark);
        Ok(Count {
            mark,
            cuts: self.cuts,
            section,
        })
    }

    pub fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        let kept = match count.section {
            CountSection::Removals => kept,
            CountSection::Values => {
                let own = self.cuts.saturating_sub(count.cuts);
                self.cuts = count.cuts;
                kept.checked_sub(own)
                    .ok_or_else(|| self.fail(TranslateError::Internal))?
            }
        };
        if self.defaults.recount(count.mark, kept) {
            return Ok(());
        }
        self.editor
            .recount(&count.mark, kept)
            .map_err(|error| self.fail(error))
    }

    pub fn recount_field(&mut self, field: Part<'a, ()>, count: u32) -> Result<(), ShapeError> {
        self.editor
            .recount(&field, count)
            .map_err(|error| self.fail(error))
    }

    pub fn discard(&mut self, from: &'a [u8], to: &'a [u8]) -> Result<(), ShapeError> {
        self.remove(from, to)?;
        self.cuts = self.cuts.saturating_add(1);
        self.count(1);
        Ok(())
    }

    pub fn predicate(&mut self, id: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.predicate = self.predicate_key(id);
        let targets = self.remaps.to.data_component_predicate_types;
        if self
            .predicate
            .is_some_and(|kind| targets.id_u16(kind).is_none())
        {
            self.predicate = None;
            return Ok(Patch::Drop(id));
        }
        let table = NameTable::DataComponentPredicateType;
        self.entry(table, id, IdForm::Plain, token).map(Patch::Keep)
    }

    pub fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Component, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Component::Skip(Patch::Keep(raw)));
        };
        let Some(target) = (self.rules.component)(self.remaps, source) else {
            return self.missing(raw, source, token).map(Component::Skip);
        };
        if self.direction() == Direction::Down {
            self.mention(target)?;
        }
        Ok(Component::Mapped { source, target })
    }

    pub fn retarget_component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        match self.component(raw, token)? {
            Component::Mapped { source, target } => {
                self.retarget(source, target, token)?;
                Ok(Patch::Keep(raw))
            }
            Component::Skip(patch) => Ok(patch),
        }
    }

    fn missing(&mut self, raw: i32, source: u32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let policy = match self.direction() {
            Direction::Down => self.rules.missing,
            Direction::Up if self.rules.droppable.contains(&source) => MissingComponent::Drop,
            Direction::Up => MissingComponent::Fail,
        };
        match policy {
            MissingComponent::Fail => {
                let components = &self.remaps.data_component_type;
                Err(self.fail(TranslateError::MissingMapping {
                    domain: components.domain(),
                    id: source,
                }))
            }
            MissingComponent::Drop => Ok(Patch::Drop(raw)),
            MissingComponent::DropMarked => {
                self.dropped = Some(token);
                Ok(Patch::Drop(raw))
            }
        }
    }

    pub fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        let marker = self
            .dropped
            .take()
            .is_some_and(|id| core::ptr::eq(id.at, from) && core::ptr::eq(id.rest, to));
        let counted = match (kind, self.rules.removal_cut) {
            (Cut::Removal(ComponentType(component)), RemovalCut::ByHistory)
                if self.direction() == Direction::Down =>
            {
                self.remaps
                    .to
                    .component_defaults
                    .is_some_and(|history| self.has_default(history, u32::from(component)))
            }
            _ => !marker,
        };
        if counted {
            self.count(1);
        }
        self.remove(from, to)
    }

    pub fn rewrite_nbt(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        needed: impl FnOnce(&[u8]) -> bool,
        rewrite: impl FnOnce(&mut NbtCompound) -> Option<u64>,
    ) -> Result<(), ShapeError> {
        if let Some(Shape::TypedNbt(table)) = walk.node(root) {
            let at = *input;
            let id = VarInt::decode(input).map_err(|_| self.fail(MALFORMED))?.0;
            self.entry(*table, id, IdForm::Plain, Token { at, rest: input })?;
        }
        let at = *input;
        let span =
            split_wire_below(input, level.saturating_sub(1)).map_err(|_| self.fail(malformed()))?;
        if span.first() != Some(&NBT_COMPOUND) {
            return Err(self.fail(malformed()));
        }
        if !needed(span) {
            return Ok(());
        }
        let mut compound = without_nbt_budget(|| NbtCompound::decode(&mut &*span))
            .map_err(|_| self.fail(malformed()))?;
        let Some(dropped) = rewrite(&mut compound) else {
            return Ok(());
        };
        self.count(dropped);
        let field = self.field(at, input)?;
        let replaced = self.editor.replace_changed(&field, &compound);
        replaced.map_err(|error| self.fail(error))
    }

    fn bee_data(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        needed: impl Fn(&[u8]) -> bool,
        mut rewrite: impl FnMut(&mut NbtCompound) -> Option<u64>,
    ) -> Result<(), ShapeError> {
        let Some(Shape::List { item, .. }) = walk.node(root) else {
            return Err(self.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*item) else {
            return Err(self.fail(TranslateError::Internal));
        };
        let Some((data, rest)) = fields.split_first() else {
            return Err(self.fail(TranslateError::Internal));
        };
        let inner = level.saturating_add(1);
        let count = VarInt::decode(input).map_err(|_| self.fail(MALFORMED))?.0;
        let count = u32::try_from(count).map_err(|_| self.fail(malformed()))?;
        for _ in 0..count {
            self.rewrite_nbt(walk, data.shape, input, inner, &needed, &mut rewrite)?;
            walk.fields(rest, input, inner, &mut CheckOnly)?;
        }
        Ok(())
    }

    #[must_use]
    pub fn nbt_component(&self, component: ComponentType) -> Option<NbtComponent> {
        let rules = self.rules.nbt;
        let key = self.component_key(component)?;
        let form = match key {
            DataComponentType::EntityData | DataComponentType::BlockEntityData => NbtForm::Compound,
            DataComponentType::Bees => NbtForm::Occupants,
            _ => return None,
        };
        let place = Place::Component(key);
        let converted = rules
            .conversions
            .iter()
            .any(|conversion| conversion.place == place);
        (converted || rules.walks_typed_data(key)).then_some(NbtComponent { place, form })
    }

    pub fn convert_nbt(
        &mut self,
        component: NbtComponent,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let rules = self.rules.nbt;
        let hop = self.direction();
        let start = *input;
        let mut refused = false;
        let rewrite = |compound: &mut NbtCompound| {
            let mut tag = NbtTag::Compound(core::mem::replace(compound, NbtCompound::new()));
            let lost = rules
                .convert_component(hop, Some(component.place), &mut tag)
                .ok();
            refused |= lost.is_none();
            if let NbtTag::Compound(converted) = tag {
                *compound = converted;
            }
            lost
        };
        let needed = |span: &[u8]| rules.reacts(hop, span);
        match component.form {
            NbtForm::Compound => {
                self.rewrite_nbt(walk, root, input, level, needed, rewrite)?;
            }
            NbtForm::Occupants => self.bee_data(walk, root, input, level, needed, rewrite)?,
        }
        if refused {
            return self.remove_later(start);
        }
        Ok(())
    }

    pub(crate) fn filters(&self, component: ComponentType) -> bool {
        self.direction() == Direction::Down
            && matches!(
                self.component_key(component),
                Some(DataComponentType::DebugStickState | DataComponentType::UseCooldown)
            )
    }

    pub fn use_cooldown(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let keys = self.rules.nbt.keys;
        let at = *input;
        let (seconds, group) = <(f32, Option<&str>)>::decode(input)
            .map_err(|_| self.fail(TranslateError::Malformed(Malformed::Stack)))?;
        let Some(substitute) = group.and_then(|group| cooldown_group(keys, group)) else {
            return Ok(());
        };
        self.replace(at, input, &(seconds, Some(substitute)))
            .map(drop)
    }

    pub(crate) fn filter(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.component_key(component) == Some(DataComponentType::UseCooldown) {
            return self.use_cooldown(input);
        }
        let rules = self.rules.nbt;
        let at = *input;
        let mut rejected = false;
        self.rewrite_nbt(
            walk,
            root,
            input,
            level,
            |_| true,
            |compound| {
                let mut tag = NbtTag::Compound(core::mem::replace(compound, NbtCompound::new()));
                let lost = rules.debug_stick(Direction::Down, &mut tag);
                rejected = lost.is_err();
                if let NbtTag::Compound(state) = tag {
                    *compound = state;
                }
                lost.ok()
            },
        )?;
        if rejected {
            self.remove_later(at)?;
        }
        Ok(())
    }

    pub fn saved_tag(&mut self, nbt: Token<'a>) -> Result<NbtTag, ShapeError> {
        let span = nbt
            .at
            .len()
            .checked_sub(nbt.rest.len())
            .and_then(|len| nbt.at.get(..len))
            .ok_or_else(|| self.fail(TranslateError::Internal))?;
        without_nbt_budget(|| NbtTag::decode(&mut &*span)).map_err(|_| self.fail(malformed()))
    }

    pub fn saved_nbt_down(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        match self.direction() {
            Direction::Down => self.saved_nbt(node, nbt),
            Direction::Up => Ok(SavedNbt::Kept),
        }
    }

    pub(crate) fn saved_nbt(
        &mut self,
        node: NodeId,
        nbt: Token<'a>,
    ) -> Result<SavedNbt, ShapeError> {
        let kind = self.predicate.take().map(Place::Predicate);
        self.saved_in(node, nbt, kind)
    }

    fn saved_in(
        &mut self,
        node: NodeId,
        nbt: Token<'a>,
        kind: Option<Place>,
    ) -> Result<SavedNbt, ShapeError> {
        let rules = self.rules.nbt;
        let hop = self.direction();
        if hop == Direction::Up && rules.conversions.is_empty() && rules.key_renames.is_empty() {
            return Ok(SavedNbt::Kept);
        }
        let (from, to) = (self.remaps.from, self.remaps.to);
        if hop == Direction::Up && debug_stick_node(from, node) {
            let mut tag = self.saved_tag(nbt)?;
            match rules.debug_stick(hop, &mut tag) {
                Ok(_) => self.replace_changed(nbt.at, nbt.rest, &tag)?,
                Err(Refused) => self.remove_later(nbt.at)?,
            }
            return Ok(SavedNbt::Kept);
        }
        let Some((place, root)) = SavedPlace::of(from.stacks, to.stacks, node) else {
            return Ok(SavedNbt::Kept);
        };
        let mut tag = self.saved_tag(nbt)?;
        match rules.saved_nbt(hop, root, &mut tag, kind) {
            Ok(lost) => {
                self.count(lost);
                self.replace_changed(nbt.at, nbt.rest, &tag)?;
                Ok(SavedNbt::Kept)
            }
            Err(Refused) => match place {
                SavedPlace::Lock => self.remove_later(nbt.at).map(|()| SavedNbt::Kept),
                SavedPlace::Predicate => Ok(SavedNbt::Removed),
            },
        }
    }

    pub fn remove_later(&mut self, start: &'a [u8]) -> Result<(), ShapeError> {
        if self.removal.replace(start).is_some() {
            return Err(self.fail(TranslateError::Internal));
        }
        Ok(())
    }

    pub fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        let component = i32::from(entry.component.0);
        let inside = self.removal.is_some_and(|start| {
            entry.id.rest.len() >= start.len() && start.len() > entry.end.len()
        });
        if !inside {
            return Ok(Patch::Keep(component));
        }
        self.removal = None;
        self.remove_entry(entry.id.at, entry.end)?;
        self.count(1);
        Ok(Patch::Drop(component))
    }

    pub(crate) fn settled(&mut self) -> Result<(), ShapeError> {
        match self.removal {
            Some(_) => Err(self.fail(TranslateError::Internal)),
            None => Ok(()),
        }
    }

    pub fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        if self.direction() == Direction::Up {
            return self.text_up(token);
        }
        let field = self.field(token.at, token.rest)?;
        let dropped = self
            .rules
            .nbt
            .text(self.editor, &field)
            .map_err(|error| self.fail(error))?;
        self.count(dropped);
        Ok(())
    }

    fn text_up(&mut self, text: Token<'a>) -> Result<(), ShapeError> {
        let rules = self.rules.nbt;
        let len = text.at.len().saturating_sub(text.rest.len());
        if !rules.up_text(text.at.get(..len).unwrap_or_default()) {
            return Ok(());
        }
        let mut tag = self.saved_tag(text)?;
        let lost = rules.tree(Direction::Up, &mut tag);
        self.count(lost);
        self.replace_changed(text.at, text.rest, &tag)
    }

    pub fn nested(
        &mut self,
        form: StackForm,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let patch = self.rules.patch;
        let mut inner = StackSplice {
            editor: &mut *self.editor,
            rules: self.rules,
            remaps: self.remaps,
            holders: self.holders,
            keys: self.keys,
            counter: &mut *self.counter,
            defaults_source: self.defaults_source,
            item: None,
            defaults: Defaults::default(),
            removal: None,
            predicate: None,
            dropped: None,
            cuts: 0,
            held: None,
        };
        let spliced = splice_stack(&mut inner, form, input, |core, input| {
            patch(core, input, level.saturating_add(1))
        });
        spliced.map_err(|error| self.fail(error))
    }

    fn set_item(&mut self, item: i32) {
        self.item = u32::try_from(item).ok();
        self.defaults = Defaults::of(self.defaults_source, self.item);
    }

    fn finish(
        &mut self,
        walked: Result<(), ShapeError>,
        rest: &'a [u8],
    ) -> Result<(), TranslateError> {
        self.editor.settle(walked)?;
        let end = self.editor.between(rest, rest)?;
        let shapes = &self.remaps().to.stacks;
        self.defaults
            .close(self.editor, self.holders, shapes, &end)
            .map_err(|_| TranslateError::Internal)
    }
}

fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| malformed())
}

const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TagForm {
    Name,
    HolderSet,
    KeptHolderSet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AdvancementPosition {
    InDisplay,
    AfterRequirements,
    KeptAfterRequirements,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrimPattern {
    Holder,
    Template,
}

#[derive(Clone, Copy)]
pub struct RecipeRules {
    pub repeated: RepeatedIds,
    pub trim_pattern: TrimPattern,
}

impl RecipeRules {
    pub const NATIVE: Self = Self {
        repeated: RepeatedIds::Keep,
        trim_pattern: TrimPattern::Holder,
    };
}

pub type StackWalk = fn(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

pub type SplicePatch =
    for<'c, 'a, 'e> fn(&mut StackSplice<'c, 'a, 'e>, &mut &'a [u8], u32) -> Result<(), ShapeError>;

pub type StackPrelude = fn(Direction, StackForm, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

pub(crate) type SlotDisplayWalk =
    fn(&StackRules, &mut Stacks<'_>, &mut Editor<'_, '_>, u32) -> Result<(), TranslateError>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MissingComponent {
    Fail,
    Drop,
    DropMarked,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RemovalCut {
    Counted,
    ByHistory,
}

pub fn mapped_component(remaps: &Remaps, source: u32) -> Option<u32> {
    remaps.data_component_type.get(source)
}

pub fn no_prelude(
    _: Direction,
    _: StackForm,
    _: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    Ok(())
}

pub struct StackRules {
    pub nbt: &'static NbtRules,
    pub patch: SplicePatch,
    pub prelude: StackPrelude,
    pub slot_display: SlotDisplayWalk,
    pub component: fn(&Remaps, u32) -> Option<u32>,
    pub missing: MissingComponent,
    pub droppable: &'static [u32],
    pub removal_cut: RemovalCut,
    pub tags: TagForm,
    pub displayed: StackForm,
    pub advancement: AdvancementPosition,
    pub recipes: RecipeRules,
}

impl StackRules {
    pub fn down(
        &self,
        stacks: &mut Stacks<'_>,
        editor: &mut Editor<'_, '_>,
    ) -> Result<(), TranslateError> {
        if editor.rest().first() == Some(&EMPTY_STACK) {
            return editor.bytes(1).map(drop);
        }
        check_source(stacks, editor)?;
        (self.prelude)(Direction::Down, StackForm::Stack, editor)?;
        self.walk(StackForm::Stack, stacks, editor)
    }

    pub fn template_down(
        &self,
        stacks: &mut Stacks<'_>,
        editor: &mut Editor<'_, '_>,
    ) -> Result<(), TranslateError> {
        (self.prelude)(Direction::Down, StackForm::Template, editor)?;
        self.walk(StackForm::Template, stacks, editor)
    }

    pub(crate) fn displayed_down(
        &self,
        stacks: &mut Stacks<'_>,
        editor: &mut Editor<'_, '_>,
    ) -> Result<(), TranslateError> {
        match self.displayed {
            StackForm::Stack => self.down(stacks, editor),
            StackForm::Template => self.template_down(stacks, editor),
        }
    }

    pub(crate) fn up(
        &self,
        stacks: &mut Stacks<'_>,
        editor: &mut Editor<'_, '_>,
    ) -> Result<(), TranslateError> {
        (self.prelude)(Direction::Up, StackForm::Stack, editor)?;
        let stack = editor.span(|editor| self.walk(StackForm::Stack, stacks, editor))?;
        editor.check_stack(&stack, &stacks.remaps().to.stacks)
    }

    pub(crate) fn required(
        &self,
        stacks: &mut Stacks<'_>,
        editor: &mut Editor<'_, '_>,
        rebuilt: &mut Vec<u8>,
        item: u32,
    ) -> Result<(), TranslateError> {
        splice_required(self, stacks, editor, rebuilt, item)
    }

    fn walk(
        &self,
        form: StackForm,
        stacks: &mut Stacks<'_>,
        editor: &mut Editor<'_, '_>,
    ) -> Result<(), TranslateError> {
        let mut rest = editor.rest();
        let mut core = StackSplice::new(self, stacks, editor);
        splice_stack(&mut core, form, &mut rest, |core, input| {
            (self.patch)(core, input, STACK_COMPONENTS_LEVEL).and_then(|()| core.settled())
        })?;
        editor.read_to(rest).map(drop)
    }
}

pub struct ComponentAt<'w, 'i, 'a> {
    pub walk: WireCheck<'w>,
    pub component: ComponentType,
    pub root: NodeId,
    pub input: &'i mut &'a [u8],
    pub level: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    Yes,
    No,
}

pub trait ComponentRule<'a>: Sized {
    fn component(
        &mut self,
        _core: &mut StackSplice<'_, 'a, '_>,
        _at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Taken, ShapeError> {
        Ok(Taken::No)
    }

    fn stack(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        site: StackSite<'a>,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let form = match site {
            StackSite::Wire(_) => StackForm::Stack,
            StackSite::Template | StackSite::Slot(_) => StackForm::Template,
        };
        core.nested(form, input, level)
    }

    fn header(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        raw: i32,
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        core.retarget_component(raw, token)
    }

    fn predicate(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        id: i32,
        _start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        core.predicate(id, token)
    }

    fn recount(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        count: Count<'a>,
        kept: u32,
    ) -> Result<(), ShapeError> {
        core.recount(count, kept)
    }

    fn saved(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        node: NodeId,
        nbt: Token<'a>,
    ) -> Result<SavedNbt, ShapeError> {
        core.saved_nbt(node, nbt)
    }
}

pub struct HopSink<'s, 'c, 'a, 'e, H> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: &'s mut H,
}

impl<'s, 'c, 'a, 'e, H: ComponentRule<'a>> HopSink<'s, 'c, 'a, 'e, H> {
    pub fn new(core: &'s mut StackSplice<'c, 'a, 'e>, hop: &'s mut H) -> Self {
        Self { core, hop }
    }
}

pub fn hop_patch<'a, H: ComponentRule<'a>>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
    mut hop: H,
) -> Result<(), ShapeError> {
    let shapes = &core.remaps().from.stacks;
    shapes.patch(input, level, &mut HopSink::new(core, &mut hop))
}

impl<'a, H: ComponentRule<'a>> WireSink<'a> for HopSink<'_, '_, 'a, '_, H> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn predicate(
        &mut self,
        id: i32,
        start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        self.hop.predicate(self.core, id, start, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.hop.header(self.core, raw, token)
    }

    fn stack(
        &mut self,
        _walk: WireCheck<'_>,
        site: StackSite<'a>,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        self.hop.stack(self.core, site, input, level)
    }

    fn takes(&self, _component: ComponentType) -> bool {
        true
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.core.filters(component) {
            return self.core.filter(walk, component, root, input, level);
        }
        let at = ComponentAt {
            walk,
            component,
            root,
            input: &mut *input,
            level,
        };
        if self.hop.component(self.core, at)? == Taken::Yes {
            return Ok(());
        }
        match self.core.nbt_component(component) {
            Some(nbt) => self.core.convert_nbt(nbt, walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        self.hop.saved(self.core, node, nbt)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        self.hop.recount(self.core, count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        self.core.cut(from, to, kind)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.core.text(token)
    }
}
