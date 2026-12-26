use crate::chunk::BlockRule;
use crate::chunk::{apply_block_rules, child_mut, retain_counted};
use crate::item_rules::{components_down, keeps_member, same_key};
use alloc::format;
use alloc::string::{String, ToString};
use mcrs_minecraft_item::dialog_field::{
    ACTIONS, BODY, CONTENTS, DESCRIPTION, DIALOG, DIALOGS, DISPLAY, EXIT_ACTION, EXTERNAL_TITLE,
    INPUTS, LABEL, NO, OPTIONS, TITLE, TOOLTIP, YES,
};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_item_shape::{NameTable, NodeId, ShapeError};
use mcrs_minecraft_item_shape_codec::{
    Rejected, SavedSink, walk_components, walk_saved, walk_stack,
};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{WireNbt, WireString, split_wire_strings, without_nbt_budget};
use mcrs_minecraft_protocol::wire::VarInt;
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_core::{
    Direction, Editor, Part, Schema, source_only_sound,
};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_text::field_name::{
    ACTION, ATLAS, CLICK_EVENT, COMPONENTS, EXTRA, HAT, HOVER_EVENT, ID, KEYBIND, NAME, NBT,
    OBJECT, PLAYER, SCORE, SELECTOR, SEPARATOR, SHOW_DIALOG, SHOW_ENTITY, SHOW_ITEM, SHOW_TEXT,
    SPRITE, TEXT, TRANSLATE, TYPE, UUID, VALUE, WITH,
};
use mcrs_minecraft_text::{ItemHover, Text, json_to_text, text_to_json};

const SOUND_ID: &str = "sound_id";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const PAYLOAD: &str = "payload";
const ADDITIONS: &str = "additions";
const LOCK: &str = "minecraft:lock";
const PREDICATES: &str = "predicates";

#[must_use]
pub fn never_changes(name: &str) -> bool {
    same_key(CUSTOM_DATA, name) || name == PAYLOAD || name == ADDITIONS
}

const ITEM: &str = "minecraft:item";
const SIGNATURE_BYTES: usize = 256;
const FILTER_PARTIAL: i32 = 2;
const BLOCK: &str = "minecraft:block";
const ENTITY_TYPE: &str = "minecraft:entity_type";
const NAMESPACE: &str = "minecraft:";
const CHAT_DECORATIONS: usize = 2;

pub struct KeySubstitute {
    pub key: &'static str,
    pub registry: &'static str,
    pub substitute: &'static str,
}

impl KeySubstitute {
    #[must_use]
    pub fn rows<'a>(table: &'a [Self], key: &str) -> &'a [Self] {
        let start = table.partition_point(|row| row.key < key);
        let end = table.partition_point(|row| row.key <= key);
        table.get(start..end).unwrap_or_default()
    }

    fn named<'a>(table: &'a [Self], key: &str) -> &'a [Self] {
        let Some(name) = ResourceLocation::parse(key) else {
            return &[];
        };
        let order = |row: &Self| {
            let full = name
                .namespace()
                .bytes()
                .chain(*b":")
                .chain(name.path().bytes());
            row.key.bytes().cmp(full)
        };
        let start = table.partition_point(|row| order(row).is_lt());
        let end = table.partition_point(|row| order(row).is_le());
        table.get(start..end).unwrap_or_default()
    }

    #[must_use]
    pub fn of<'a, R>(table: &'a [Self], key: &str, registry: R) -> Option<&'a Self>
    where
        R: PartialEq<&'static str>,
    {
        let rows = Self::named(table, key);
        rows.iter()
            .find(|row| registry == row.registry)
            .or_else(|| {
                rows.iter()
                    .find(|row| registry == ITEM && row.registry == BLOCK)
            })
    }
}

#[must_use]
pub fn direct_sound(key: String) -> NbtTag {
    let mut direct = NbtCompound::new();
    direct.put_string(SOUND_ID, key);
    NbtTag::Compound(direct)
}

pub struct AtlasSubstitute {
    pub atlas: &'static str,
    pub substitute: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Component(DataComponentType),
    Predicate(DataComponentPredicateType),
}

pub struct NbtConversion {
    pub place: Place,
    pub convert: fn(Direction, &mut NbtTag) -> Step,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Kept,
    Changed { lost: u64 },
    Removed,
}

impl Step {
    pub fn compared(value: &mut NbtTag, convert: impl FnOnce(&mut NbtTag) -> u64) -> Self {
        let before = value.clone();
        let lost = convert(value);
        if *value == before {
            Self::Kept
        } else {
            Self::Changed { lost }
        }
    }
}

pub(crate) enum WalkedNbt {
    Kept,
    Changed { tag: NbtTag, lost: u64 },
    Removed,
}

pub struct NbtRules {
    pub layouts: Option<LayoutPair>,
    pub keys: &'static [KeySubstitute],
    pub item: Option<fn(&NbtRules, &mut NbtCompound) -> HoverItem>,
    pub conversions: &'static [NbtConversion],
    pub uuid: Option<fn(Option<&NbtTag>) -> bool>,
    pub atlases: &'static [AtlasSubstitute],
    pub objects: ObjectContent,
    pub removed_clicks: &'static [&'static str],
    pub events: Option<fn(&mut NbtCompound, &mut Mapped)>,
    pub blocks: &'static [BlockRule],
    pub renames: &'static [(DataComponentType, &'static str)],
    pub key_renames: &'static [KeySubstitute],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverItem {
    Kept(u64),
    Removed,
}

impl HoverItem {
    pub fn components(
        item: &mut NbtCompound,
        map: impl FnOnce(&str, &mut NbtCompound) -> u64,
    ) -> Self {
        let source = item.get_string(ID).unwrap_or_default().to_string();
        match child_mut(item, COMPONENTS) {
            Some(NbtTag::Compound(components)) if !components.is_empty() => {
                Self::Kept(map(&source, components))
            }
            _ => Self::Kept(0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Item,
    Entity,
    Text,
}

struct MappedTag {
    tag: NbtTag,
    dropped: u64,
}

#[derive(Clone, Copy, Default)]
pub struct Mapped {
    pub changed: bool,
    pub dropped: u64,
}

impl NbtRules {
    pub fn text<'a, T>(
        &self,
        e: &mut Editor<'a, '_>,
        text: &Part<'a, T>,
    ) -> Result<u64, TranslateError> {
        let mut marked = false;
        let mut rest = text.bytes();
        split_wire_strings(&mut rest, |string| marked |= self.marks_rewrite(string))
            .map_err(|_| MALFORMED)?;
        if !marked {
            return Ok(0);
        }
        let Some(mapped) = self.map_nbt(text.bytes(), Self::walk)? else {
            return Ok(0);
        };
        e.replace_changed(text, &mapped.tag)?;
        Ok(mapped.dropped)
    }

    pub fn tree(&self, text: &mut NbtTag) -> u64 {
        let mut mapped = Mapped::default();
        self.walk(text, &mut mapped);
        mapped.dropped
    }

    pub(crate) fn optional_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        if *e.read::<u8>()?.value() == 0 {
            return Ok(0);
        }
        let text = e.read::<WireNbt>()?;
        self.text(e, &text)
    }

    fn map_nbt(
        &self,
        span: &[u8],
        map: impl FnOnce(&Self, &mut NbtTag, &mut Mapped),
    ) -> Result<Option<MappedTag>, TranslateError> {
        let mut rest = span;
        let mut tag = without_nbt_budget(|| NbtTag::decode(&mut rest)).map_err(|_| MALFORMED)?;
        let mut mapped = Mapped::default();
        map(self, &mut tag, &mut mapped);
        Ok(mapped.changed.then_some(MappedTag {
            tag,
            dropped: mapped.dropped,
        }))
    }

    fn next_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let text = e.read::<WireNbt>()?;
        self.text(e, &text)
    }

    pub(crate) fn dialog_nbt(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let dialog = e.read::<WireNbt>()?;
        let mapped = self.map_nbt(dialog.bytes(), |hovers, tag, mapped| {
            if let NbtTag::Compound(dialog) = tag {
                hovers.dialog(dialog, mapped);
            }
        })?;
        let Some(mapped) = mapped else {
            return Ok(0);
        };
        e.replace_changed(&dialog, &mapped.tag)?;
        Ok(mapped.dropped)
    }

    pub(crate) fn json_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let field = e.read::<&[u8]>()?;
        let json = core::str::from_utf8(field.value()).map_err(|_| MALFORMED)?;
        let mut tag = if self.events.is_some() {
            json_to_text(json).ok_or(MALFORMED)?
        } else {
            let text: Text<ItemHover> = json.parse().map_err(|_| MALFORMED)?;
            to_nbt_tag(&text).map_err(|_| TranslateError::Internal)?
        };
        let mut mapped = Mapped::default();
        self.walk(&mut tag, &mut mapped);
        if !mapped.changed {
            return Ok(0);
        }
        let json = if self.events.is_some() {
            text_to_json(&tag).map_err(|_| TranslateError::Internal)?
        } else {
            from_tag::<Text<ItemHover>>(tag)
                .map_err(|_| TranslateError::Internal)?
                .to_string()
        };
        e.replace(&field, &json.as_bytes())?;
        Ok(mapped.dropped)
    }

    pub fn map_item_data<'a>(
        &self,
        e: &mut Editor<'a, '_>,
        mut decoration: impl FnMut(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
    ) -> Result<u64, TranslateError> {
        e.read::<VarInt>()?;
        e.bytes(2)?;
        let mut dropped = 0u64;
        if *e.read::<u8>()?.value() != 0 {
            for _ in 0..*e.length()?.value() {
                decoration(e)?;
                e.bytes(3)?;
                dropped = dropped.saturating_add(self.optional_text(e)?);
            }
        }
        Ok(dropped)
    }

    pub fn player_chat<'a>(
        &self,
        e: &mut Editor<'a, '_>,
        filter: impl FnOnce(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
    ) -> Result<u64, TranslateError> {
        e.read::<VarInt>()?;
        e.bytes(16)?;
        e.read::<VarInt>()?;
        if *e.read::<u8>()?.value() != 0 {
            e.bytes(SIGNATURE_BYTES)?;
        }
        e.read::<&[u8]>()?;
        e.bytes(16)?;
        for _ in 0..*e.length()?.value() {
            if e.read::<VarInt>()?.value().0 == 0 {
                e.bytes(SIGNATURE_BYTES)?;
            }
        }
        let unsigned = self.optional_text(e)?;
        if e.read::<VarInt>()?.value().0 == FILTER_PARTIAL {
            filter(e)?;
        }
        Ok(unsigned.saturating_add(self.chat_names(e)?))
    }

    fn chat_names(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let mut dropped = 0u64;
        if e.read::<VarInt>()?.value().0 == 0 {
            for _ in 0..CHAT_DECORATIONS {
                e.read::<&[u8]>()?;
                for _ in 0..*e.length()?.value() {
                    e.read::<VarInt>()?;
                }
                dropped = dropped.saturating_add(self.next_text(e)?);
            }
        }
        Ok(dropped
            .saturating_add(self.next_text(e)?)
            .saturating_add(self.optional_text(e)?))
    }

    fn walk(&self, tag: &mut NbtTag, mapped: &mut Mapped) {
        match tag {
            NbtTag::List(texts) => texts.iter_mut().for_each(|text| self.walk(text, mapped)),
            NbtTag::Compound(text) => {
                if self.objects == ObjectContent::Literal && literal_object(text) {
                    mapped.changed = true;
                    mapped.dropped = mapped.dropped.saturating_add(1);
                }
                let mut removed = false;
                let mut silenced = false;
                for (name, child) in &mut text.child_tags {
                    match (name.as_str(), child) {
                        (EXTRA | WITH | SEPARATOR, child) => self.walk(child, mapped),
                        (HOVER_EVENT, NbtTag::Compound(hover)) => {
                            removed |= self.hover(hover, mapped) == HoverItem::Removed;
                        }
                        (CLICK_EVENT, NbtTag::Compound(click)) => {
                            if self.removes_click(click) {
                                silenced = true;
                            } else {
                                self.click(click, ACTION, mapped);
                            }
                        }
                        (ATLAS, NbtTag::String(atlas)) => self.atlas(atlas, mapped),
                        _ => {}
                    }
                }
                if silenced {
                    text.child_tags.retain(|(name, _)| name != CLICK_EVENT);
                    mapped.changed = true;
                    mapped.dropped = mapped.dropped.saturating_add(1);
                }
                if removed {
                    text.child_tags.retain(|(name, _)| name != HOVER_EVENT);
                    mapped.changed = true;
                    mapped.dropped = mapped.dropped.saturating_add(1);
                }
                if let Some(events) = self.events {
                    events(text, mapped);
                }
            }
            _ => {}
        }
    }

    fn removes_click(&self, event: &NbtCompound) -> bool {
        event
            .get_string(ACTION)
            .is_some_and(|action| self.removed_clicks.contains(&bare(action)))
    }

    fn atlas(&self, atlas: &mut String, mapped: &mut Mapped) {
        let Some(row) = self
            .atlases
            .iter()
            .find(|row| bare(row.atlas) == bare(atlas))
        else {
            return;
        };
        *atlas = row.substitute.to_string();
        mapped.changed = true;
    }

    fn marks_rewrite(&self, string: WireString<'_>) -> bool {
        match string {
            WireString::Key(key) if key == ATLAS.as_bytes() => !self.atlases.is_empty(),
            WireString::Key(key) if key == CLICK_EVENT.as_bytes() => {
                !self.removed_clicks.is_empty() || self.events.is_some()
            }
            WireString::Key(key) if OBJECT_KEYS.iter().any(|object| key == object.as_bytes()) => {
                self.objects == ObjectContent::Literal
            }
            WireString::Key(key) => self.events.is_some() && key == HOVER_EVENT.as_bytes(),
            WireString::Value(value) if value == SHOW_ITEM.as_bytes() => true,
            WireString::Value(value) if value == SHOW_ENTITY.as_bytes() => self.uuid.is_some(),
            WireString::Value(value) => match value.strip_prefix(NAMESPACE.as_bytes()) {
                Some(bare) => bare == SHOW_DIALOG.as_bytes() || self.substitutes_entity(value),
                None => value == SHOW_DIALOG.as_bytes(),
            },
        }
    }

    fn substitutes_entity(&self, key: &[u8]) -> bool {
        !self.keys.is_empty()
            && core::str::from_utf8(key).is_ok_and(|key| {
                KeySubstitute::rows(self.keys, key)
                    .iter()
                    .any(|row| row.registry == ENTITY_TYPE)
            })
    }

    fn hover(&self, hover: &mut NbtCompound, mapped: &mut Mapped) -> HoverItem {
        let action = match hover.get_string(ACTION) {
            Some(SHOW_ITEM) => Action::Item,
            Some(SHOW_ENTITY) => Action::Entity,
            Some(SHOW_TEXT) => Action::Text,
            _ => return HoverItem::Kept(0),
        };
        if action == Action::Item {
            return self.item(hover, mapped);
        }
        if action == Action::Entity && self.uuid.is_some_and(|accepts| !accepts(hover.get(UUID))) {
            return HoverItem::Removed;
        }
        for (name, child) in &mut hover.child_tags {
            match (action, name.as_str(), child) {
                (Action::Entity, ID, NbtTag::String(key)) => self.key(ENTITY_TYPE, key, mapped),
                (Action::Entity, NAME, text) | (Action::Text, VALUE, text) => {
                    self.walk(text, mapped);
                }
                _ => {}
            }
        }
        HoverItem::Kept(0)
    }

    fn item(&self, item: &mut NbtCompound, mapped: &mut Mapped) -> HoverItem {
        let Some(named) = self.item else {
            return self.shaped_item(item, mapped);
        };
        let listed = matches!(item.get(COMPONENTS), Some(NbtTag::Compound(components)) if !components.is_empty());
        let kept = named(self, item);
        let HoverItem::Kept(dropped) = kept else {
            return kept;
        };
        if listed {
            mapped.changed = true;
            mapped.dropped = mapped.dropped.saturating_add(dropped);
        }
        for (name, child) in &mut item.child_tags {
            if let (ID, NbtTag::String(key)) = (name.as_str(), child) {
                self.key(ITEM, key, mapped);
            }
        }
        kept
    }

    fn shaped_item(&self, item: &mut NbtCompound, mapped: &mut Mapped) -> HoverItem {
        let Some(pair) = self.layouts else {
            return HoverItem::Kept(0);
        };
        let mut stack = NbtTag::Compound(core::mem::replace(item, NbtCompound::new()));
        let mut sink = Down::new(self, pair.older);
        let walked = walk_stack(pair.older.stacks, &mut stack, pair.older, &mut sink);
        let (Ok(()), NbtTag::Compound(stack)) = (walked, stack) else {
            return HoverItem::Removed;
        };
        *item = stack;
        mapped.changed |= sink.mapped.changed;
        mapped.dropped = mapped.dropped.saturating_add(sink.mapped.dropped);
        HoverItem::Kept(sink.mapped.dropped)
    }

    #[must_use]
    pub fn components(&self, item: &str, components: &mut NbtCompound) -> u64 {
        let Some(pair) = self.layouts else {
            return 0;
        };
        let mut sink = Down::new(self, pair.older);
        SavedSink::stack(&mut sink, item, components);
        let walked = walk_components(pair.older.stacks, components, pair.older, &mut sink);
        if walked.is_err() {
            let lost = retain_counted(&mut components.child_tags, |_| false);
            return sink.mapped.dropped.saturating_add(lost);
        }
        sink.mapped.dropped
    }

    pub(crate) fn saved_nbt(
        &self,
        hop: Direction,
        root: NodeId,
        mut tag: NbtTag,
    ) -> Result<WalkedNbt, ShapeError> {
        let Some(pair) = self.layouts else {
            return Ok(WalkedNbt::Kept);
        };
        if hop == Direction::Up {
            let mut sink = Up {
                rules: self,
                source: pair.newer,
                changed: false,
            };
            walk_saved(pair.newer.stacks, root, &mut tag, pair.newer, &mut sink)?;
            return Ok(if sink.changed {
                WalkedNbt::Changed { tag, lost: 0 }
            } else {
                WalkedNbt::Kept
            });
        }
        let mut sink = Down::new(self, pair.older);
        if walk_saved(pair.older.stacks, root, &mut tag, pair.older, &mut sink).is_err() {
            return Ok(WalkedNbt::Removed);
        }
        Ok(if sink.mapped.changed {
            WalkedNbt::Changed {
                tag,
                lost: sink.mapped.dropped,
            }
        } else {
            WalkedNbt::Kept
        })
    }

    pub(crate) fn filter_debug_stick(&self, state: &mut NbtTag) -> u64 {
        filter_debug_stick(self.keys, self.blocks, Direction::Down, state, |_, _| {})
    }

    pub(crate) fn convert(&self, hop: Direction, place: Option<Place>, value: &mut NbtTag) -> Step {
        self.conversions
            .iter()
            .find(|conversion| Some(conversion.place) == place)
            .map_or(Step::Kept, |conversion| (conversion.convert)(hop, value))
    }

    fn rename(&self, key: &mut String) {
        if self.renames.is_empty() {
            return;
        }
        let Some(component) = DataComponentType::read(key.trim_start_matches('!')) else {
            return;
        };
        if let Some((_, older)) = self.renames.iter().find(|row| row.0 == component) {
            let mut renamed: String = key.chars().take_while(|&prefix| prefix == '!').collect();
            renamed.push_str(older);
            *key = renamed;
        }
    }

    pub(crate) fn lock(&self, lock: &mut NbtTag) -> Option<u64> {
        let root = self.layouts?.older.stacks.root_node(ITEM_PREDICATE_ROOT)?;
        let tag = core::mem::replace(lock, NbtTag::End);
        match self.saved_nbt(Direction::Down, root, tag.clone()) {
            Ok(WalkedNbt::Kept) => {
                *lock = tag;
                Some(0)
            }
            Ok(WalkedNbt::Changed { tag, lost }) => {
                *lock = tag;
                Some(lost)
            }
            Ok(WalkedNbt::Removed) | Err(_) => None,
        }
    }

    fn click(&self, event: &mut NbtCompound, field: &str, mapped: &mut Mapped) {
        if event.get_string(field).map(bare) != Some(SHOW_DIALOG) {
            return;
        }
        for (name, child) in &mut event.child_tags {
            if let (DIALOG, NbtTag::Compound(dialog)) = (name.as_str(), child) {
                self.dialog(dialog, mapped);
            }
        }
    }

    fn dialog(&self, dialog: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut dialog.child_tags {
            match name.as_str() {
                TITLE | EXTERNAL_TITLE => self.walk(child, mapped),
                BODY => each(child, |element| self.element(element, mapped)),
                INPUTS => each(child, |input| self.input(input, mapped)),
                ACTION | YES | NO | EXIT_ACTION | ACTIONS => {
                    each(child, |button| self.button(button, mapped));
                }
                DIALOGS => each(child, |inline| self.dialog(inline, mapped)),
                _ => {}
            }
        }
    }

    fn element(&self, element: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut element.child_tags {
            match (name.as_str(), child) {
                (CONTENTS, text) => self.walk(text, mapped),
                (mcrs_minecraft_item::dialog_field::ITEM, NbtTag::Compound(item)) => {
                    self.item(item, mapped);
                }
                (DESCRIPTION, NbtTag::Compound(message)) if message.get(CONTENTS).is_some() => {
                    self.element(message, mapped);
                }
                (DESCRIPTION, text) => self.walk(text, mapped),
                _ => {}
            }
        }
    }

    fn input(&self, input: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut input.child_tags {
            match name.as_str() {
                LABEL => self.walk(child, mapped),
                OPTIONS => each(child, |option| {
                    for (name, display) in &mut option.child_tags {
                        if name == DISPLAY {
                            self.walk(display, mapped);
                        }
                    }
                }),
                _ => {}
            }
        }
    }

    fn button(&self, button: &mut NbtCompound, mapped: &mut Mapped) {
        for (name, child) in &mut button.child_tags {
            match (name.as_str(), child) {
                (LABEL | TOOLTIP, text) => self.walk(text, mapped),
                (ACTION, NbtTag::Compound(action)) => self.click(action, TYPE, mapped),
                _ => {}
            }
        }
    }

    fn key(&self, registry: &str, key: &mut String, mapped: &mut Mapped) {
        if let Some(row) = KeySubstitute::of(self.keys, key, registry) {
            *key = row.substitute.to_string();
            mapped.changed = true;
        }
    }
}

struct Down<'h> {
    rules: &'h NbtRules,
    older: &'static Layouts,
    mapped: Mapped,
}

impl<'h> Down<'h> {
    fn new(rules: &'h NbtRules, older: &'static Layouts) -> Self {
        Self {
            rules,
            older,
            mapped: Mapped::default(),
        }
    }

    fn lose(&mut self, lost: u64) {
        self.mapped.changed = true;
        self.mapped.dropped = self.mapped.dropped.saturating_add(lost);
    }

    fn converts_predicate(
        &mut self,
        kind: Option<DataComponentPredicateType>,
        value: &mut NbtTag,
    ) -> bool {
        match self
            .rules
            .convert(Direction::Down, kind.map(Place::Predicate), value)
        {
            Step::Kept => true,
            Step::Changed { lost } => {
                self.lose(lost);
                true
            }
            Step::Removed => false,
        }
    }
}

impl SavedSink for Down<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        let older = Schema::of(self.older.protocol);
        let change = substitute_entry(table, name, self.rules.keys, older);
        self.mapped.changed |= change != EntryChange::Kept;
        Ok(())
    }

    fn keeps(&mut self, table: NameTable, member: &NbtTag) -> bool {
        let kept = keeps_member(self.rules.layouts, table, member);
        if !kept {
            self.lose(1);
        }
        kept
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        self.rules.walk(text, &mut self.mapped);
        Ok(())
    }

    fn component_key(&mut self, name: &mut String) {
        let before = name.len();
        self.rules.rename(name);
        self.mapped.changed |= name.len() != before;
    }

    fn predicate(&mut self, id: u16, value: &mut NbtTag) -> bool {
        let kind = self
            .older
            .data_component_predicate_types
            .and_then(|order| order.key(u32::from(id)));
        self.converts_predicate(kind, value)
    }

    fn component_predicate(&mut self, name: &str, value: &mut NbtTag) -> bool {
        self.converts_predicate(DataComponentPredicateType::read(name), value)
    }

    fn stack(&mut self, item: &str, components: &mut NbtCompound) {
        for (name, _) in &mut components.child_tags {
            self.component_key(name);
        }
        let listed = components.child_tags.len();
        let lost = components_down(self.rules.layouts, item, components);
        self.mapped.changed |= listed != components.child_tags.len();
        self.mapped.dropped = self.mapped.dropped.saturating_add(lost);
    }

    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        let component = self.older.component_type(u32::from(component.0));
        let place = component.map(Place::Component);
        match self.rules.convert(Direction::Down, place, value) {
            Step::Kept => {}
            Step::Changed { lost } => self.lose(lost),
            Step::Removed => return Err(ShapeError::Malformed),
        }
        if component == Some(DataComponentType::DebugStickState) {
            let lost = self.rules.filter_debug_stick(value);
            if lost > 0 {
                self.lose(lost);
            }
        }
        Ok(())
    }

    fn rejected(&mut self, key: Rejected, _: ShapeError) -> Result<(), ShapeError> {
        self.lose(u64::from(key != Rejected::Removal));
        Ok(())
    }
}

struct Up<'h> {
    rules: &'h NbtRules,
    source: &'static Layouts,
    changed: bool,
}

impl SavedSink for Up<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        let NbtTag::String(key) = name else {
            return Ok(());
        };
        let full = full_key(key);
        let registry = table.registry();
        if let Some(row) = self
            .rules
            .key_renames
            .iter()
            .find(|row| row.key == full && registry == row.registry)
        {
            *key = row.substitute.to_string();
            self.changed = true;
        }
        Ok(())
    }

    fn text(&mut self, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        let place = self
            .source
            .component_type(u32::from(component.0))
            .map(Place::Component);
        let step = self.rules.convert(Direction::Up, place, value);
        self.changed |= step != Step::Kept;
        Ok(())
    }
}

fn each(tag: &mut NbtTag, mut visit: impl FnMut(&mut NbtCompound)) {
    match tag {
        NbtTag::Compound(compound) => visit(compound),
        NbtTag::List(list) => {
            for element in list {
                if let NbtTag::Compound(compound) = element {
                    visit(compound);
                }
            }
        }
        _ => {}
    }
}

fn bare(key: &str) -> &str {
    key.strip_prefix(NAMESPACE).unwrap_or(key)
}

pub(crate) const OBJECT_KEYS: [&str; 3] = [OBJECT, SPRITE, PLAYER];
const OTHER_CONTENTS: [&str; 6] = [TEXT, TRANSLATE, SCORE, SELECTOR, KEYBIND, NBT];
const OBJECT_FIELDS: [&str; 6] = [TYPE, OBJECT, SPRITE, ATLAS, PLAYER, HAT];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObjectContent {
    Keep,
    Literal,
}

pub fn literal_object(text: &mut NbtCompound) -> bool {
    let has = |key: &str| text.child_tags.iter().any(|(name, _)| name == key);
    let object = match text.get_string(TYPE) {
        Some(kind) => kind == OBJECT,
        None => {
            OBJECT_KEYS.iter().any(|key| has(key)) && !OTHER_CONTENTS.iter().any(|key| has(key))
        }
    };
    if !object {
        return false;
    }
    let label = match (text.get_string(SPRITE), text.get(PLAYER)) {
        (Some(sprite), _) => String::from(sprite),
        (None, Some(NbtTag::String(name))) => name.clone(),
        (None, Some(NbtTag::Compound(profile))) => {
            String::from(profile.get_string(NAME).unwrap_or_default())
        }
        _ => String::new(),
    };
    text.child_tags
        .retain(|(name, _)| !OBJECT_FIELDS.contains(&name.as_str()));
    text.put_string(TEXT, format!("[{label}]"));
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListSounds {
    PerString,
    AnyDirectsAll,
    Skip,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SoundIdKey {
    Skip,
    Substitute,
}

#[derive(Clone, Copy)]
pub struct SoundRule {
    pub older: Schema,
    pub degraded: u64,
    pub lists: ListSounds,
    pub sound_id: SoundIdKey,
}

impl SoundRule {
    #[must_use]
    pub const fn of(
        older: Option<Schema>,
        degraded: u64,
        lists: ListSounds,
        sound_id: SoundIdKey,
    ) -> Option<Self> {
        match older {
            Some(older) => Some(Self {
                older,
                degraded,
                lists,
                sound_id,
            }),
            None => None,
        }
    }
}

pub struct KeyWalk<H: Copy> {
    pub keys: fn(H, &mut String),
    pub hint: fn(&str) -> H,
    pub list_hint: fn(H) -> H,
    pub sound: Option<SoundRule>,
}

impl KeyWalk<()> {
    #[must_use]
    pub const fn flat(keys: fn((), &mut String), sound: Option<SoundRule>) -> Self {
        Self {
            keys,
            hint: |_| (),
            list_hint: |hint| hint,
            sound,
        }
    }
}

impl<H: Copy> KeyWalk<H> {
    fn source_only(&self, key: &str) -> bool {
        self.sound
            .is_some_and(|rule| source_only_sound(rule.older, key))
    }

    pub fn tag(
        &self,
        tag: &mut NbtTag,
        hint: H,
        compound: &mut impl FnMut(&mut NbtCompound) -> u64,
    ) -> u64 {
        match tag {
            NbtTag::Compound(inner) => compound(inner),
            NbtTag::List(list) => self.list(list, hint, compound),
            NbtTag::String(key) => {
                let degraded = match self.sound {
                    Some(rule)
                        if rule.lists == ListSounds::PerString
                            && source_only_sound(rule.older, key) =>
                    {
                        *tag = direct_sound(core::mem::take(key));
                        return rule.degraded;
                    }
                    _ => 0,
                };
                (self.keys)(hint, key);
                degraded
            }
            _ => 0,
        }
    }

    pub fn child(
        &self,
        name: &str,
        child: &mut NbtTag,
        compound: &mut impl FnMut(&mut NbtCompound) -> u64,
    ) -> u64 {
        if never_changes(name) {
            return 0;
        }
        let hint = (self.hint)(name);
        match child {
            NbtTag::String(_) if name == TEXT || name == TRANSLATE => return 0,
            NbtTag::List(list) if name == WITH => {
                return list
                    .iter_mut()
                    .filter(|child| !matches!(child, NbtTag::String(_)))
                    .map(|child| self.tag(child, hint, compound))
                    .fold(0, u64::saturating_add);
            }
            _ => {}
        }
        let NbtTag::String(key) = child else {
            return self.tag(child, hint, compound);
        };
        let Some(rule) = self.sound else {
            (self.keys)(hint, key);
            return 0;
        };
        if name == SOUND_ID {
            if rule.sound_id == SoundIdKey::Substitute {
                (self.keys)(hint, key);
            }
            return 0;
        }
        if source_only_sound(rule.older, key) {
            *child = direct_sound(core::mem::take(key));
            return rule.degraded;
        }
        (self.keys)(hint, key);
        0
    }

    fn list(
        &self,
        list: &mut [NbtTag],
        hint: H,
        compound: &mut impl FnMut(&mut NbtCompound) -> u64,
    ) -> u64 {
        let hint = (self.list_hint)(hint);
        let direct = self.sound.is_some_and(|rule| {
            rule.lists == ListSounds::AnyDirectsAll
                && list
                    .iter()
                    .any(|child| matches!(child, NbtTag::String(key) if self.source_only(key)))
        });
        let mut degraded = 0u64;
        for child in list {
            let lost = match child {
                NbtTag::String(key) if direct => {
                    (self.keys)(hint, key);
                    *child = direct_sound(core::mem::take(key));
                    0
                }
                _ => self.tag(child, hint, compound),
            };
            degraded = degraded.saturating_add(lost);
        }
        degraded
    }
}

pub struct CompoundWalk<H: Copy> {
    pub keys: KeyWalk<H>,
    pub reshape: fn(&mut NbtCompound),
    pub predicates: fn(&NbtRules, &mut NbtCompound) -> u64,
}

impl<H: Copy> CompoundWalk<H> {
    pub fn tag(&self, rules: &NbtRules, tag: &mut NbtTag, hint: H) -> u64 {
        self.keys
            .tag(tag, hint, &mut |compound| self.compound(rules, compound))
    }

    pub fn compound(&self, rules: &NbtRules, compound: &mut NbtCompound) -> u64 {
        (self.reshape)(compound);
        apply_block_rules(compound, rules.blocks);
        let item = compound
            .get(COMPONENTS)
            .and(compound.get_string(ID))
            .map(ToString::to_string)
            .unwrap_or_default();
        let mut dropped = 0u64;
        compound.child_tags.retain_mut(|(name, child)| {
            if same_key(LOCK, name) {
                let lost = rules.lock(child);
                dropped = dropped.saturating_add(lost.unwrap_or(1));
                return lost.is_some();
            }
            if let NbtTag::Compound(components) = child
                && name == COMPONENTS
            {
                dropped = dropped.saturating_add(rules.components(&item, components));
                return true;
            }
            if let NbtTag::Compound(predicates) = child
                && name == PREDICATES
            {
                dropped = dropped.saturating_add((self.predicates)(rules, predicates));
            }
            if let NbtTag::String(atlas) = child
                && name == ATLAS
                && !rules.atlases.is_empty()
            {
                rules.atlas(atlas, &mut Mapped::default());
                return true;
            }
            dropped = dropped.saturating_add(
                self.keys
                    .child(name, child, &mut |inner| self.compound(rules, inner)),
            );
            true
        });
        dropped
    }
}

pub fn filter_debug_stick(
    table: &[KeySubstitute],
    blocks: &[BlockRule],
    direction: Direction,
    state: &mut NbtTag,
    mut rename: impl FnMut(&mut String, &mut NbtTag),
) -> u64 {
    let NbtTag::Compound(state) = state else {
        return 0;
    };
    retain_counted(&mut state.child_tags, |(block, property)| {
        rename(block, property);
        direction == Direction::Up
            || !source_only_block(table, block) && !source_only_property(blocks, block, property)
    })
}

fn source_only_block(table: &[KeySubstitute], block: &str) -> bool {
    KeySubstitute::rows(table, &full_key(block))
        .iter()
        .any(|row| row.registry == BLOCK && row.key != row.substitute)
}

fn source_only_property(blocks: &[BlockRule], block: &str, property: &NbtTag) -> bool {
    let NbtTag::String(property) = property else {
        return false;
    };
    let block = full_key(block);
    blocks
        .binary_search_by_key(&block.as_str(), |rule| rule.block)
        .ok()
        .and_then(|at| blocks.get(at))
        .is_some_and(|rule| rule.dropped.contains(&property.as_str()))
}

pub fn substitute_key(table: &[KeySubstitute], key: &mut String) {
    if let Some(row) = KeySubstitute::rows(table, key).first() {
        *key = row.substitute.to_string();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryChange {
    Kept,
    Substituted,
    Direct,
}

#[must_use]
pub fn substitute_entry(
    table: NameTable,
    name: &mut NbtTag,
    keys: &[KeySubstitute],
    older: Option<Schema>,
) -> EntryChange {
    let NbtTag::String(key) = name else {
        return EntryChange::Kept;
    };
    if table == NameTable::SoundEvent
        && let Some(older) = older
    {
        let full = full_key(key);
        if source_only_sound(older, &full) {
            *name = direct_sound(full);
            return EntryChange::Direct;
        }
    }
    let Some(row) = KeySubstitute::of(keys, key, table.registry()) else {
        return EntryChange::Kept;
    };
    *key = row.substitute.to_string();
    EntryChange::Substituted
}

#[must_use]
pub fn full_key(key: &str) -> String {
    ResourceLocationBuf::read(key).map_or_else(|_| key.to_string(), |name| name.to_string())
}

#[must_use]
pub fn substitute_of(table: &[KeySubstitute], key: &str) -> Option<&'static str> {
    KeySubstitute::rows(table, &full_key(key))
        .first()
        .map(|row| row.substitute)
}
