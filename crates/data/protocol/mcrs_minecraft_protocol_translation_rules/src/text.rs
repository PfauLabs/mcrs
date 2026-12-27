use crate::chunk::BlockRule;
use crate::chunk::{apply_block_rules, child_mut, retain_counted};
use crate::item_rules::{components_down, drop_attribute_modifiers, keeps_member, same_key};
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
use mcrs_minecraft_item_shape_codec::{SavedSink, walk_components, walk_saved, walk_stack};
use mcrs_minecraft_nbt::{
    BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ID, LIST_ID, LONG_ID, SHORT_ID,
    STRING_ID, split_wire_payload,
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
const HIDDEN_COMPONENTS: &str = "hidden_components";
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
        let (namespace, path) = (name.namespace().as_bytes(), name.path().as_bytes());
        let order = |row: &Self| {
            row.key
                .bytes()
                .cmp(namespace.iter().chain(b":").chain(path).copied())
        };
        let start = table.partition_point(|row| order(row).is_lt());
        let rows = table.get(start..).unwrap_or_default();
        let end = start.saturating_add(rows.iter().take_while(|row| order(row).is_eq()).count());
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
pub enum Side {
    Older,
    Newer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Component(DataComponentType),
    Predicate(DataComponentPredicateType),
    Sound,
}

pub struct ValueRule {
    pub place: Place,
    pub convert: fn(Direction, &mut NbtTag) -> Result<u64, Refused>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

#[derive(Clone, Copy)]
pub struct FieldRule {
    pub holds: fn(&str) -> bool,
    pub convert: fn(Direction, &mut NbtCompound) -> u64,
}

pub struct NbtRules {
    pub layouts: Option<LayoutPair>,
    pub down_source: Side,
    pub keys: &'static [KeySubstitute],
    pub texts: TextForm,
    pub finish: Option<fn(Direction, &mut NbtCompound) -> Result<u64, Refused>>,
    pub conversions: &'static [ValueRule],
    pub fields: &'static [FieldRule],
    pub uuid: Option<fn(Option<&NbtTag>) -> bool>,
    pub atlases: &'static [AtlasSubstitute],
    pub objects: ObjectContent,
    pub removed_clicks: &'static [&'static str],
    pub events: Option<fn(&mut NbtCompound) -> u64>,
    pub blocks: &'static [BlockRule],
    pub renames: &'static [(DataComponentType, &'static str)],
    pub key_renames: &'static [KeySubstitute],
    pub reads: fn(Direction, WireString<'_>) -> bool,
}

#[derive(Clone, Copy)]
pub enum TextForm {
    Nbt,
    Json {
        components: &'static [DataComponentType],
        read_json: fn(&mut NbtTag) -> u64,
        read_nbt: fn(&mut NbtTag) -> u64,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Item,
    Entity,
    Text,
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
        let (mapped, lost) = self.map_nbt(text.bytes(), Self::walk)?;
        e.replace_changed(text, &mapped)?;
        Ok(lost)
    }

    pub fn tree(&self, hop: Direction, text: &mut NbtTag) -> u64 {
        match hop {
            Direction::Down => {
                let mut lost = 0;
                self.walk(text, &mut lost);
                lost
            }
            Direction::Up => self.up_forms(text),
        }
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
        map: impl FnOnce(&Self, &mut NbtTag, &mut u64),
    ) -> Result<(NbtTag, u64), TranslateError> {
        let mut rest = span;
        let mut tag = without_nbt_budget(|| NbtTag::decode(&mut rest)).map_err(|_| MALFORMED)?;
        let mut lost = 0;
        map(self, &mut tag, &mut lost);
        Ok((tag, lost))
    }

    fn next_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let text = e.read::<WireNbt>()?;
        self.text(e, &text)
    }

    pub(crate) fn dialog_nbt(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let dialog = e.read::<WireNbt>()?;
        let (mapped, lost) = self.map_nbt(dialog.bytes(), |hovers, tag, lost| {
            if let NbtTag::Compound(dialog) = tag {
                hovers.dialog(dialog, lost);
            }
        })?;
        e.replace_changed(&dialog, &mapped)?;
        Ok(lost)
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
        let read = tag.clone();
        let mut lost = 0;
        self.walk(&mut tag, &mut lost);
        if tag == read {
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
        Ok(lost)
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

    fn walk(&self, tag: &mut NbtTag, lost: &mut u64) {
        match tag {
            NbtTag::List(texts) => texts.iter_mut().for_each(|text| self.walk(text, lost)),
            NbtTag::Compound(text) => {
                if self.objects == ObjectContent::Literal && literal_object(text) {
                    *lost = lost.saturating_add(1);
                }
                let mut removed = false;
                let mut silenced = false;
                for (name, child) in &mut text.child_tags {
                    match (name.as_str(), child) {
                        (EXTRA | WITH | SEPARATOR, child) => self.walk(child, lost),
                        (HOVER_EVENT, NbtTag::Compound(hover)) => {
                            removed |= self.hover(hover, lost).is_err();
                        }
                        (CLICK_EVENT, NbtTag::Compound(click)) => {
                            if self.removes_click(click) {
                                silenced = true;
                            } else {
                                self.click(click, ACTION, lost);
                            }
                        }
                        (ATLAS, NbtTag::String(atlas)) => self.atlas(atlas),
                        _ => {}
                    }
                }
                if silenced {
                    text.child_tags.retain(|(name, _)| name != CLICK_EVENT);
                    *lost = lost.saturating_add(1);
                }
                if removed {
                    text.child_tags.retain(|(name, _)| name != HOVER_EVENT);
                    *lost = lost.saturating_add(1);
                }
                if let Some(events) = self.events {
                    *lost = lost.saturating_add(events(text));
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

    fn atlas(&self, atlas: &mut String) {
        let Some(row) = self
            .atlases
            .iter()
            .find(|row| bare(row.atlas) == bare(atlas))
        else {
            return;
        };
        *atlas = row.substitute.to_string();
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

    fn hover(&self, hover: &mut NbtCompound, lost: &mut u64) -> Result<(), Refused> {
        let action = match hover.get_string(ACTION) {
            Some(SHOW_ITEM) => Action::Item,
            Some(SHOW_ENTITY) => Action::Entity,
            Some(SHOW_TEXT) => Action::Text,
            _ => return Ok(()),
        };
        if action == Action::Item {
            return self.item(hover, lost);
        }
        if action == Action::Entity && self.uuid.is_some_and(|accepts| !accepts(hover.get(UUID))) {
            return Err(Refused);
        }
        for (name, child) in &mut hover.child_tags {
            match (action, name.as_str(), child) {
                (Action::Entity, ID, NbtTag::String(key)) => self.key(ENTITY_TYPE, key),
                (Action::Entity, NAME, text) | (Action::Text, VALUE, text) => {
                    self.walk(text, lost);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn item(&self, item: &mut NbtCompound, lost: &mut u64) -> Result<(), Refused> {
        let dropped = self.stack(Direction::Down, item)?;
        *lost = lost.saturating_add(dropped);
        Ok(())
    }

    pub fn stack(&self, hop: Direction, stack: &mut NbtCompound) -> Result<u64, Refused> {
        let Some(mut walker) = Walker::new(self, hop) else {
            return Ok(0);
        };
        let source = walker.source;
        let mut tag = NbtTag::Compound(core::mem::take(stack));
        let walked = walk_stack(source.stacks, &mut tag, source, &mut walker);
        let (Ok(()), NbtTag::Compound(walked)) = (walked, tag) else {
            return Err(Refused);
        };
        *stack = walked;
        walker.finish(stack)
    }

    #[must_use]
    pub fn json(&self, text: &mut NbtTag) -> Option<u64> {
        remove_hovers(text, HOVER_EVENT);
        let lost = self.tree(Direction::Down, text);
        *text = NbtTag::String(text_to_json(text).ok()?);
        Some(lost)
    }

    #[must_use]
    pub(crate) fn components(
        &self,
        hop: Direction,
        item: &str,
        components: &mut NbtCompound,
    ) -> u64 {
        let Some(mut walker) = Walker::new(self, hop) else {
            return 0;
        };
        let source = walker.source;
        SavedSink::stack(&mut walker, item, components);
        let walked = walk_components(source.stacks, components, source, &mut walker);
        if walked.is_err() {
            let lost = retain_counted(&mut components.child_tags, |_| false);
            return walker.lost.saturating_add(lost);
        }
        walker.lost
    }

    pub(crate) fn saved_nbt(
        &self,
        hop: Direction,
        root: NodeId,
        tag: &mut NbtTag,
        converted: Option<Place>,
    ) -> Result<u64, Refused> {
        let Some(mut walker) = Walker::new(self, hop) else {
            return Ok(0);
        };
        let source = walker.source;
        walker.lose(self.convert(hop, converted, tag)?);
        walk_saved(source.stacks, root, tag, source, &mut walker).map_err(|_| Refused)?;
        match tag {
            NbtTag::Compound(value) => walker.finish(value),
            _ => Ok(walker.lost),
        }
    }

    pub(crate) fn debug_stick(&self, hop: Direction, state: &mut NbtTag) -> Result<u64, Refused> {
        let place = Some(Place::Component(DataComponentType::DebugStickState));
        let converted = self.convert(hop, place, state)?;
        let filtered = filter_debug_stick(self.keys, self.blocks, hop, state, |_, _| {});
        Ok(converted.saturating_add(filtered))
    }

    pub(crate) fn convert(
        &self,
        hop: Direction,
        place: Option<Place>,
        value: &mut NbtTag,
    ) -> Result<u64, Refused> {
        self.conversions
            .iter()
            .find(|conversion| Some(conversion.place) == place)
            .map_or(Ok(0), |conversion| (conversion.convert)(hop, value))
    }

    fn hidden_components(&self, display: &mut NbtTag) {
        let NbtTag::Compound(display) = display else {
            return;
        };
        let Some(NbtTag::List(names)) = child_mut(display, HIDDEN_COMPONENTS) else {
            return;
        };
        let Some(pair) = self.layouts else {
            return;
        };
        let older = pair.older.data_component_types;
        let newer = pair.newer.data_component_types;
        let holds = |known: &[&str], name: &str| known.iter().any(|known| same_key(known, name));
        names.retain_mut(|name| {
            let NbtTag::String(name) = name else {
                return true;
            };
            let sent = name.clone();
            self.rename(Direction::Down, name);
            *name != sent || holds(older.names(), name) || !holds(newer.names(), name)
        });
    }

    fn rename(&self, hop: Direction, key: &mut String) {
        if self.renames.is_empty() {
            return;
        }
        let name = key.trim_start_matches('!');
        let renamed = match hop {
            Direction::Down => DataComponentType::read(name)
                .and_then(|component| self.renames.iter().find(|row| row.0 == component))
                .map(|row| row.1),
            Direction::Up => self
                .renames
                .iter()
                .find(|row| same_key(row.1, name))
                .map(|row| row.0.as_static_str()),
        };
        let Some(renamed) = renamed else {
            return;
        };
        *key = key
            .chars()
            .take_while(|&mark| mark == '!')
            .chain(renamed.chars())
            .collect();
    }

    pub(crate) fn up_text(&self, span: &[u8]) -> bool {
        !(self.conversions.is_empty() && self.key_renames.is_empty())
            && self.may_change(Direction::Up, span)
    }

    #[must_use]
    pub(crate) fn may_change(&self, hop: Direction, span: &[u8]) -> bool {
        let Some(walker) = Walker::new(self, hop) else {
            return true;
        };
        let scan = Scan {
            rules: self,
            hop,
            source: walker.source,
            older: walker.older,
        };
        let Some((&kind, mut payload)) = span.split_first() else {
            return true;
        };
        scan.value(&mut payload, kind).is_none()
    }

    fn up_forms(&self, tag: &mut NbtTag) -> u64 {
        let mut lost = 0u64;
        match tag {
            NbtTag::List(list) => {
                for child in list {
                    lost = lost.saturating_add(self.up_forms(child));
                }
            }
            NbtTag::Compound(compound) => {
                lost = self.apply_fields(Direction::Up, compound);
                let item = compound
                    .get(COMPONENTS)
                    .and(compound.get_string(ID))
                    .map(ToString::to_string)
                    .unwrap_or_default();
                compound.child_tags.retain_mut(|(name, child)| {
                    if never_changes(name) {
                        return true;
                    }
                    if same_key(LOCK, name) {
                        return self.keeps_lock(Direction::Up, child, &mut lost);
                    }
                    let dropped = if let NbtTag::Compound(components) = child
                        && name == COMPONENTS
                    {
                        self.components(Direction::Up, &item, components)
                    } else {
                        self.up_forms(child)
                    };
                    lost = lost.saturating_add(dropped);
                    true
                });
            }
            _ => {}
        }
        lost
    }

    fn apply_fields(&self, hop: Direction, compound: &mut NbtCompound) -> u64 {
        self.fields.iter().fold(0, |lost, row| {
            lost.saturating_add((row.convert)(hop, compound))
        })
    }

    pub fn lock(&self, hop: Direction, lock: &mut NbtTag) -> Result<u64, Refused> {
        let root = Walker::new(self, hop)
            .and_then(|walker| walker.source.stacks.root_node(ITEM_PREDICATE_ROOT));
        self.saved_nbt(hop, root.ok_or(Refused)?, lock, None)
    }

    pub fn keeps_lock(&self, hop: Direction, lock: &mut NbtTag, lost: &mut u64) -> bool {
        let Ok(more) = self.lock(hop, lock) else {
            *lost = lost.saturating_add(1);
            return false;
        };
        *lost = lost.saturating_add(more);
        true
    }

    fn click(&self, event: &mut NbtCompound, field: &str, lost: &mut u64) {
        if event.get_string(field).map(bare) != Some(SHOW_DIALOG) {
            return;
        }
        for (name, child) in &mut event.child_tags {
            if let (DIALOG, NbtTag::Compound(dialog)) = (name.as_str(), child) {
                self.dialog(dialog, lost);
            }
        }
    }

    fn dialog(&self, dialog: &mut NbtCompound, lost: &mut u64) {
        dialog.child_tags.retain_mut(|(name, child)| {
            match name.as_str() {
                TITLE | EXTERNAL_TITLE => self.walk(child, lost),
                BODY => return self.body(child, lost),
                INPUTS => each(child, |input| self.input(input, lost)),
                ACTION | YES | NO | EXIT_ACTION | ACTIONS => {
                    each(child, |button| self.button(button, lost));
                }
                DIALOGS => each(child, |inline| self.dialog(inline, lost)),
                _ => {}
            }
            true
        });
    }

    fn body(&self, body: &mut NbtTag, lost: &mut u64) -> bool {
        match body {
            NbtTag::Compound(element) => self.element(element, lost),
            NbtTag::List(elements) => {
                elements.retain_mut(|element| self.body(element, lost));
                true
            }
            _ => true,
        }
    }

    fn element(&self, element: &mut NbtCompound, lost: &mut u64) -> bool {
        let dropped = *lost;
        for (name, child) in &mut element.child_tags {
            match (name.as_str(), child) {
                (CONTENTS, text) => self.walk(text, lost),
                (mcrs_minecraft_item::dialog_field::ITEM, NbtTag::Compound(item)) => {
                    if self.item(item, lost).is_err() {
                        *lost = dropped.saturating_add(1);
                        return false;
                    }
                }
                (DESCRIPTION, NbtTag::Compound(message)) if message.get(CONTENTS).is_some() => {
                    self.element(message, lost);
                }
                (DESCRIPTION, text) => self.walk(text, lost),
                _ => {}
            }
        }
        true
    }

    fn input(&self, input: &mut NbtCompound, lost: &mut u64) {
        for (name, child) in &mut input.child_tags {
            match name.as_str() {
                LABEL => self.walk(child, lost),
                OPTIONS => each(child, |option| {
                    for (name, display) in &mut option.child_tags {
                        if name == DISPLAY {
                            self.walk(display, lost);
                        }
                    }
                }),
                _ => {}
            }
        }
    }

    fn button(&self, button: &mut NbtCompound, lost: &mut u64) {
        for (name, child) in &mut button.child_tags {
            match (name.as_str(), child) {
                (LABEL | TOOLTIP, text) => self.walk(text, lost),
                (ACTION, NbtTag::Compound(action)) => self.click(action, TYPE, lost),
                _ => {}
            }
        }
    }

    fn key(&self, registry: &str, key: &mut String) {
        if let Some(row) = KeySubstitute::of(self.keys, key, registry) {
            *key = row.substitute.to_string();
        }
    }
}

struct Scan<'h> {
    rules: &'h NbtRules,
    hop: Direction,
    source: &'static Layouts,
    older: &'static Layouts,
}

impl Scan<'_> {
    fn value(&self, input: &mut &[u8], kind: u8) -> Option<()> {
        match kind {
            STRING_ID => {
                let value = take_string(input)?;
                self.clears(WireString::Value(value))
            }
            LIST_ID => {
                let (&element, rest) = input.split_first()?;
                let (count, rest) = rest.split_first_chunk()?;
                *input = rest;
                for _ in 0..i32::from_be_bytes(*count) {
                    self.value(input, element)?;
                }
                Some(())
            }
            COMPOUND_ID => loop {
                let (kind, name) = take_entry(input)?;
                if kind == END_ID {
                    return Some(());
                }
                self.entry(input, kind, name)?;
            },
            _ => skip(input, kind),
        }
    }

    fn entry(&self, input: &mut &[u8], kind: u8, name: &[u8]) -> Option<()> {
        let text = core::str::from_utf8(name).ok();
        if text.is_some_and(|name| same_key(LOCK, name)) {
            return None;
        }
        self.clears(WireString::Key(name))?;
        if text.is_some_and(never_changes) {
            return skip(input, kind);
        }
        if kind == COMPOUND_ID && name == COMPONENTS.as_bytes() {
            return self.components(input);
        }
        self.value(input, kind)
    }

    fn clears(&self, string: WireString<'_>) -> Option<()> {
        let rules = self.rules;
        let generic = self.hop == Direction::Down
            && (rules.marks_rewrite(string)
                || match string {
                    WireString::Key(key) => key == PREDICATES.as_bytes(),
                    WireString::Value(value) => {
                        core::str::from_utf8(value).is_ok_and(|value| self.substitutes(value))
                    }
                });
        let (WireString::Key(text) | WireString::Value(text)) = string;
        let held = core::str::from_utf8(text)
            .is_ok_and(|text| rules.fields.iter().any(|row| (row.holds)(text)));
        (!generic && !held && !(rules.reads)(self.hop, string)).then_some(())
    }

    fn substitutes(&self, value: &str) -> bool {
        !KeySubstitute::named(self.rules.keys, value).is_empty()
            || Schema::of(self.older.protocol).is_some_and(|older| source_only_sound(older, value))
            || self
                .rules
                .blocks
                .binary_search_by_key(&value, |rule| rule.block)
                .is_ok()
    }

    fn components(&self, input: &mut &[u8]) -> Option<()> {
        loop {
            let (kind, name) = take_entry(input)?;
            if kind == END_ID {
                return Some(());
            }
            self.component(input, kind, core::str::from_utf8(name).ok()?)?;
        }
    }

    fn component(&self, input: &mut &[u8], kind: u8, name: &str) -> Option<()> {
        let bare = name.strip_prefix('!');
        let removal = bare.is_some();
        let name = bare.unwrap_or(name);
        let component = DataComponentType::read(name)?;
        let id = ComponentType(self.source.component_id(component)?);
        let renames = self.rules.renames.iter().any(|row| match self.hop {
            Direction::Down => row.0 == component,
            Direction::Up => same_key(row.1, name),
        });
        let converts = self
            .rules
            .conversions
            .iter()
            .any(|conversion| conversion.place == Place::Component(component));
        let source_only =
            self.hop == Direction::Down && self.older.component_id(component).is_none();
        if renames || source_only {
            return None;
        }
        if removal {
            return skip(input, kind);
        }
        if converts || component == DataComponentType::DebugStickState {
            return None;
        }
        match kind {
            COMPOUND_ID if never_changes(component.as_static_str()) => skip(input, kind),
            _ => self.number(input, kind, id),
        }
    }

    fn number(&self, input: &mut &[u8], kind: u8, component: ComponentType) -> Option<()> {
        let mut number = match kind {
            BYTE_ID => NbtTag::Byte(i8::from_be_bytes(*take_chunk(input)?)),
            SHORT_ID => NbtTag::Short(i16::from_be_bytes(*take_chunk(input)?)),
            INT_ID => NbtTag::Int(i32::from_be_bytes(*take_chunk(input)?)),
            LONG_ID => NbtTag::Long(i64::from_be_bytes(*take_chunk(input)?)),
            FLOAT_ID => NbtTag::Float(f32::from_be_bytes(*take_chunk(input)?)),
            DOUBLE_ID => NbtTag::Double(f64::from_be_bytes(*take_chunk(input)?)),
            _ => return None,
        };
        let mut walker = Walker::new(self.rules, self.hop)?;
        let root = self.source.stacks.component_root(component)?;
        let sent = number.clone();
        walk_saved(
            self.source.stacks,
            root,
            &mut number,
            self.source,
            &mut walker,
        )
        .ok()?;
        (walker.lost == 0 && number == sent).then_some(())
    }
}

fn take_chunk<'a, const N: usize>(input: &mut &'a [u8]) -> Option<&'a [u8; N]> {
    let (chunk, rest) = input.split_first_chunk()?;
    *input = rest;
    Some(chunk)
}

fn take_string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = u16::from_be_bytes(*take_chunk(input)?);
    let (string, rest) = input.split_at_checked(usize::from(length))?;
    *input = rest;
    Some(string)
}

fn take_entry<'a>(input: &mut &'a [u8]) -> Option<(u8, &'a [u8])> {
    let [kind] = *take_chunk(input)?;
    if kind == END_ID {
        return Some((kind, &[]));
    }
    Some((kind, take_string(input)?))
}

fn skip(input: &mut &[u8], kind: u8) -> Option<()> {
    split_wire_payload(input, kind, 0).ok().map(drop)
}

struct Walker<'h> {
    rules: &'h NbtRules,
    hop: Direction,
    source: &'static Layouts,
    older: &'static Layouts,
    json: bool,
    lost: u64,
}

impl<'h> Walker<'h> {
    fn new(rules: &'h NbtRules, hop: Direction) -> Option<Self> {
        let pair = rules.layouts?;
        let source = match (hop, rules.down_source) {
            (Direction::Down, Side::Older) | (Direction::Up, Side::Newer) => pair.older,
            (Direction::Down, Side::Newer) | (Direction::Up, Side::Older) => pair.newer,
        };
        Some(Self {
            rules,
            hop,
            source,
            older: pair.older,
            json: false,
            lost: 0,
        })
    }

    fn lose(&mut self, lost: u64) {
        self.lost = self.lost.saturating_add(lost);
    }

    fn finish(&mut self, value: &mut NbtCompound) -> Result<u64, Refused> {
        if let Some(finish) = self.rules.finish {
            self.lose(finish(self.hop, value)?);
        }
        Ok(self.lost)
    }

    fn drop_unheld_removals(&self, components: &mut NbtCompound) -> u64 {
        let held = |layouts: &Layouts, key: &str| {
            let names = layouts.data_component_types.names();
            names.iter().any(|held| same_key(held, key))
        };
        retain_counted(&mut components.child_tags, |(name, _)| {
            let mut renamed = name.clone();
            self.rules.rename(self.hop, &mut renamed);
            renamed
                .strip_prefix('!')
                .is_none_or(|key| !held(self.older, key) || held(self.source, key))
        })
    }

    fn converts_predicate(
        &mut self,
        kind: Option<DataComponentPredicateType>,
        value: &mut NbtTag,
    ) -> bool {
        let converted = self
            .rules
            .convert(self.hop, kind.map(Place::Predicate), value);
        converted.map(|lost| self.lose(lost)).is_ok()
    }
}

impl SavedSink for Walker<'_> {
    fn entry(&mut self, table: NameTable, name: &mut NbtTag) -> Result<(), ShapeError> {
        match self.hop {
            Direction::Down => {
                let older = Schema::of(self.older.protocol);
                substitute_entry(table, name, self.rules.keys, older);
            }
            Direction::Up => {
                if table == NameTable::SoundEvent {
                    let converted = self.rules.convert(Direction::Up, Some(Place::Sound), name);
                    self.lose(converted.map_err(|Refused| ShapeError::Malformed)?);
                }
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
                }
            }
        }
        Ok(())
    }

    fn keeps(&mut self, table: NameTable, member: &NbtTag) -> bool {
        let kept = self.hop == Direction::Up || keeps_member(self.rules.layouts, table, member);
        if !kept {
            self.lose(1);
        }
        kept
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        match (self.hop, self.rules.texts) {
            (Direction::Down, TextForm::Json { .. }) if self.json => {
                let lost = self.rules.json(text).ok_or(ShapeError::Malformed)?;
                self.lose(lost);
            }
            (Direction::Down, _) => self.rules.walk(text, &mut self.lost),
            (
                Direction::Up,
                TextForm::Json {
                    read_json,
                    read_nbt,
                    ..
                },
            ) => {
                let read = if self.json { read_json } else { read_nbt };
                let lost = read(text);
                self.lose(lost);
            }
            (Direction::Up, TextForm::Nbt) => {
                let lost = self.rules.tree(Direction::Up, text);
                self.lose(lost);
            }
        }
        Ok(())
    }

    fn component_key(&mut self, name: &mut String) {
        self.rules.rename(self.hop, name);
    }

    fn predicate(&mut self, id: u16, value: &mut NbtTag) -> bool {
        let kind = self
            .source
            .data_component_predicate_types
            .key(u32::from(id));
        self.converts_predicate(kind, value)
    }

    fn component_predicate(&mut self, name: &str, value: &mut NbtTag) -> bool {
        self.converts_predicate(DataComponentPredicateType::read(name), value)
    }

    fn stack(&mut self, item: &str, components: &mut NbtCompound) {
        if self.hop == Direction::Up {
            let lost = self.drop_unheld_removals(components);
            self.lose(lost);
            return;
        }
        for (name, _) in &mut components.child_tags {
            self.component_key(name);
        }
        if self.rules.finish.is_some() {
            return;
        }
        self.lose(components_down(self.rules.layouts, item, components));
    }

    fn component(
        &mut self,
        component: ComponentType,
        value: &mut NbtTag,
    ) -> Result<(), ShapeError> {
        let component = self.source.component_type(u32::from(component.0));
        if let TextForm::Json { components, .. } = self.rules.texts {
            self.json = component.is_some_and(|component| components.contains(&component));
        }
        let stick = component == Some(DataComponentType::DebugStickState);
        let converted = if stick && self.rules.finish.is_none() {
            self.rules.debug_stick(self.hop, value)
        } else {
            self.rules
                .convert(self.hop, component.map(Place::Component), value)
        };
        self.lose(converted.map_err(|Refused| ShapeError::Malformed)?);
        if self.hop == Direction::Down && component == Some(DataComponentType::TooltipDisplay) {
            self.rules.hidden_components(value);
        }
        Ok(())
    }

    fn losses(&self) -> u64 {
        self.lost
    }

    fn set_losses(&mut self, losses: u64) {
        self.lost = losses;
    }
}

pub fn attribute_modifiers(
    layouts: Option<LayoutPair>,
    hop: Direction,
    modifiers: &mut NbtTag,
) -> Result<u64, Refused> {
    Ok(match hop {
        Direction::Down => drop_attribute_modifiers(layouts, modifiers),
        Direction::Up => 0,
    })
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

pub fn each_text(tag: &mut NbtTag, visit: &mut impl FnMut(&mut NbtCompound)) {
    match tag {
        NbtTag::List(texts) => texts.iter_mut().for_each(|text| each_text(text, visit)),
        NbtTag::Compound(text) => {
            for (name, child) in &mut text.child_tags {
                if matches!(name.as_str(), EXTRA | WITH | SEPARATOR) {
                    each_text(child, visit);
                }
            }
            visit(text);
        }
        _ => {}
    }
}

pub fn remove_hovers(text: &mut NbtTag, hover: &str) {
    each_text(text, &mut |text| {
        text.child_tags.retain(|(name, _)| name != hover);
    });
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

fn literal_object(text: &mut NbtCompound) -> bool {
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

pub const TEXT_FIELDS: [&str; 12] = [
    "minecraft:custom_name",
    "minecraft:item_name",
    "CustomName",
    "description",
    "title",
    "author",
    "style",
    "LastOutput",
    "error_message",
    TEXT,
    TRANSLATE,
    "fallback",
];
pub const TEXT_LISTS: [&str; 2] = ["messages", "filtered_messages"];

#[must_use]
pub fn holds_text(fields: &[&str], name: &str) -> bool {
    fields.iter().any(|field| same_key(field, name))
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

    pub(crate) fn tag(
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
            NbtTag::String(_) if holds_text(&TEXT_FIELDS, name) => return 0,
            NbtTag::List(list) if name == WITH || holds_text(&TEXT_LISTS, name) => {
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

pub struct CompoundWalk<H: Copy, C = ()> {
    pub keys: KeyWalk<H>,
    pub reshape: fn(&mut NbtCompound, &mut C),
    pub field: fn(&NbtRules, &str, &mut NbtTag) -> Option<u64>,
    pub predicates: fn(&NbtRules, &mut NbtCompound) -> u64,
}

impl<H: Copy> CompoundWalk<H> {
    pub fn tag(&self, rules: &NbtRules, hop: Direction, tag: &mut NbtTag, hint: H) -> u64 {
        self.tag_in(rules, hop, tag, hint, &mut ())
    }

    pub fn compound(&self, rules: &NbtRules, compound: &mut NbtCompound) -> u64 {
        self.compound_in(rules, compound, &mut ())
    }
}

impl<H: Copy, C> CompoundWalk<H, C> {
    pub fn tag_in(
        &self,
        rules: &NbtRules,
        hop: Direction,
        tag: &mut NbtTag,
        hint: H,
        context: &mut C,
    ) -> u64 {
        match hop {
            Direction::Down => self.keys.tag(tag, hint, &mut |compound| {
                self.compound_in(rules, compound, context)
            }),
            Direction::Up => rules.up_forms(tag),
        }
    }

    pub(crate) fn compound_in(
        &self,
        rules: &NbtRules,
        compound: &mut NbtCompound,
        context: &mut C,
    ) -> u64 {
        (self.reshape)(compound, context);
        let converted = rules.apply_fields(Direction::Down, compound);
        let literal = rules.objects == ObjectContent::Literal && literal_object(compound);
        apply_block_rules(compound, rules.blocks);
        let item = compound
            .get(COMPONENTS)
            .and(compound.get_string(ID))
            .map(ToString::to_string)
            .unwrap_or_default();
        let mut dropped = converted.saturating_add(u64::from(literal));
        compound.child_tags.retain_mut(|(name, child)| {
            if same_key(LOCK, name) {
                return rules.keeps_lock(Direction::Down, child, &mut dropped);
            }
            if let NbtTag::Compound(components) = child
                && name == COMPONENTS
            {
                dropped =
                    dropped.saturating_add(rules.components(Direction::Down, &item, components));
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
                rules.atlas(atlas);
                return true;
            }
            if let Some(lost) = (self.field)(rules, name, child) {
                dropped = dropped.saturating_add(lost);
                return true;
            }
            dropped = dropped.saturating_add(self.keys.child(name, child, &mut |inner| {
                self.compound_in(rules, inner, context)
            }));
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

fn substitute_entry(
    table: NameTable,
    name: &mut NbtTag,
    keys: &[KeySubstitute],
    older: Option<Schema>,
) {
    let NbtTag::String(key) = name else {
        return;
    };
    if table == NameTable::SoundEvent
        && let Some(older) = older
    {
        let full = full_key(key);
        if source_only_sound(older, &full) {
            *name = direct_sound(full);
            return;
        }
    }
    if let Some(row) = KeySubstitute::of(keys, key, table.registry()) {
        *key = row.substitute.to_string();
    }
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
