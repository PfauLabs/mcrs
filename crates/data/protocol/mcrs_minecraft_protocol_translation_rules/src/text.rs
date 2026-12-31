use crate::chunk::BlockRule;
use crate::chunk::{NAME as STATE_NAME, apply_block_rules, bare_key, block_rule, retain_entries};
use crate::item_rules::{
    components_down, same_key, source_only_component, source_only_in, source_only_name,
    source_only_test,
};
use alloc::borrow::Cow;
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
    SavedSink, TextPlace, walk_components, walk_saved, walk_stack,
};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::{CompoundRef, NbtCompound, NbtTag, TagRef, TagString};
use mcrs_minecraft_protocol::nbt::{EncodedTag, NetworkTag, StrRef, StringPlace};
use mcrs_minecraft_protocol::wire::VarInt;
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair, Layouts};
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
use mcrs_minecraft_text::parse_hyphenated_uuid;
use mcrs_minecraft_text::{ItemHover, Text, json_to_text, text_to_json};

const UUID_INTS: usize = 4;
const SOUND_ID: &str = "sound_id";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const COOLDOWN_GROUP: &str = "cooldown_group";
const PAYLOAD: &str = "payload";
const ADDITIONS: &str = "additions";
const LOCK: &str = "minecraft:lock";
const FALLBACK: &str = "fallback";
const PREDICATES: &str = "predicates";

#[must_use]
fn never_changes(name: &str) -> bool {
    same_key(CUSTOM_DATA, name) || name == PAYLOAD || name == ADDITIONS
}

const ITEM: &str = "minecraft:item";
const SIGNATURE_BYTES: usize = 256;
const FILTER_PARTIAL: i32 = 2;
const BLOCK: &str = "minecraft:block";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";
const KEPT_VALUES: [&str; 5] = [
    "minecraft:custom_data",
    "minecraft:entity_data",
    "minecraft:block_entity_data",
    "minecraft:bucket_entity_data",
    "minecraft:bees",
];
const ENTITY_TYPE: &str = "minecraft:entity_type";
const NAMESPACE: &str = "minecraft:";
const CHAT_DECORATIONS: usize = 2;
const COUNT: &str = "count";

pub const BLOCK_STATE_FIELDS: [&str; 6] = [
    "BlockState",
    "block_state",
    "carriedBlockState",
    "inBlockState",
    "DisplayState",
    "blockState",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    FullKeys,
    Entity,
    SpawnData,
    Potential,
    Item,
    ItemHolder,
    State,
    Sherds,
    Id,
    Other,
}

impl Position {
    pub fn fields(self, compound: CompoundRef<'_>) -> impl Fn(&str, TagRef<'_>) -> Self + use<> {
        let id = match self {
            Self::FullKeys => false,
            Self::Entity | Self::Item | Self::State => true,
            _ => is_stack(compound),
        };
        move |name, value| {
            let identifies = id && name == ID || self == Self::State && name == STATE_NAME;
            if identifies && matches!(value, TagRef::String(_)) {
                Self::Id
            } else {
                self.of_field(name)
            }
        }
    }

    fn of_field(self, name: &str) -> Self {
        match (self, name) {
            (Self::FullKeys, _) => Self::FullKeys,
            (Self::ItemHolder | Self::Sherds, _) | (_, "Item" | "item" | "FireworksItem") => {
                Self::Item
            }
            (Self::Entity, "Passengers") | (Self::SpawnData, "entity") | (_, "entity_data") => {
                Self::Entity
            }
            (Self::Potential, "data") | (_, "SpawnData" | "spawn_data") => Self::SpawnData,
            (_, "SpawnPotentials" | "spawn_potentials") => Self::Potential,
            (_, "equipment") => Self::ItemHolder,
            (_, "sherds") => Self::Sherds,
            (_, name) if BLOCK_STATE_FIELDS.contains(&name) => Self::State,
            _ => Self::Other,
        }
    }
}

fn is_stack(compound: CompoundRef<'_>) -> bool {
    matches!(
        compound.get(COUNT),
        Some(TagRef::Byte(_) | TagRef::Short(_) | TagRef::Int(_) | TagRef::Long(_))
    ) || compound.get_compound(COMPONENTS).is_some()
}

fn is_short(key: &str) -> bool {
    !key.contains(':') || key.starts_with(':')
}

pub struct KeySubstitute {
    pub key: &'static str,
    pub registry: &'static str,
    pub substitute: &'static str,
}

impl KeySubstitute {
    #[must_use]
    pub fn rows<'a>(table: &'a [Self], key: &str) -> &'a [Self] {
        Self::named(table, bare_key(key.as_bytes()))
    }

    fn named<'a>(table: &'a [Self], bare: &[u8]) -> &'a [Self] {
        let order = |row: &Self| {
            let row = row.key.as_bytes().get(NAMESPACE.len()..);
            row.unwrap_or_default().cmp(bare)
        };
        if table.first().is_none_or(|row| order(row).is_gt())
            || table.last().is_none_or(|row| order(row).is_lt())
        {
            return &[];
        }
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
        let rows = Self::rows(table, key);
        rows.iter()
            .find(|row| registry == row.registry)
            .or_else(|| {
                rows.iter()
                    .find(|row| registry == ITEM && row.registry == BLOCK)
            })
    }
}

pub(crate) fn cooldown_group(keys: &[KeySubstitute], group: &str) -> Option<&'static str> {
    KeySubstitute::of(keys, group, ITEM).map(|row| row.substitute)
}

#[must_use]
pub fn direct_sound(key: impl Into<NbtTag>) -> NbtTag {
    let mut direct = NbtCompound::new();
    direct.insert(SOUND_ID, key);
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
    pub keys: &'static [KeySubstitute],
    pub texts: TextForm,
    pub stack: Option<fn(Direction, Option<&str>, &mut NbtCompound) -> u64>,
    pub conversions: &'static [ValueRule],
    pub fields: &'static [FieldRule],
    pub atlases: &'static [AtlasSubstitute],
    pub objects: ObjectContent,
    pub removed_clicks: &'static [&'static str],
    pub events: Option<fn(Direction, &mut NbtCompound) -> u64>,
    pub blocks: &'static [BlockRule],
    pub renames: &'static [(DataComponentType, &'static str)],
    pub key_renames: &'static [KeySubstitute],
    pub prefer: &'static [KeyPreference],
    pub sound: Option<SoundRule>,
    pub typed: TypedData,
    pub typed_fields: TypedFields,
}

#[derive(Clone, Copy)]
pub struct KeyPreference {
    pub field: Option<&'static str>,
    pub registry: &'static str,
    pub reach: Reach,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Value,
    ValueAndList,
}

#[derive(Clone, Copy)]
pub enum TypedData {
    Kept,
    UpForms,
    Walked,
    WalkedBy(&'static NbtRules),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TypedFields {
    Mapped,
    Kept,
}

#[derive(Clone, Copy)]
pub enum TextForm {
    Nbt,
    Json {
        components: &'static [DataComponentType],
        read_json: fn(&mut NbtTag) -> u64,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Item,
    Entity,
    Text,
}

pub(crate) fn holds_entity_nbt(component: DataComponentType) -> bool {
    matches!(
        component,
        DataComponentType::EntityData
            | DataComponentType::BlockEntityData
            | DataComponentType::Bees
    )
}

impl NbtRules {
    pub const EMPTY: Self = Self {
        layouts: None,
        keys: &[],
        texts: TextForm::Nbt,
        stack: None,
        conversions: &[],
        fields: &[],
        atlases: &[],
        objects: ObjectContent::Keep,
        removed_clicks: &[],
        events: None,
        blocks: &[],
        renames: &[],
        key_renames: &[],
        prefer: &[],
        sound: None,
        typed: TypedData::Kept,
        typed_fields: TypedFields::Mapped,
    };

    pub fn text<'a>(
        &self,
        e: &mut Editor<'a, '_>,
        text: &Part<'a, NetworkTag<'a>>,
    ) -> Result<u64, TranslateError> {
        let mut marked = false;
        text.value().tag().visit_strings(|place, string| {
            marked = marked || self.marks_rewrite(place, string);
        });
        self.rewrite_marked(e, text, marked)
    }

    pub(crate) fn span_text<'a, T>(
        &self,
        e: &mut Editor<'a, '_>,
        text: &Part<'a, T>,
    ) -> Result<u64, TranslateError> {
        let mut marked = false;
        NetworkTag::read_strings(&mut text.bytes(), |place, string| {
            marked = marked || self.marks_rewrite(place, string);
        })
        .map_err(|_| MALFORMED)?;
        self.rewrite_marked(e, text, marked)
    }

    fn rewrite_marked<'a, T>(
        &self,
        e: &mut Editor<'a, '_>,
        text: &Part<'a, T>,
        marked: bool,
    ) -> Result<u64, TranslateError> {
        if !marked {
            return Ok(0);
        }
        let (mapped, lost) = self.map_nbt(text.bytes(), |nbt_rules, tag, lost| {
            nbt_rules.walk(tag, TextPlace::Lenient, lost);
        })?;
        e.replace_changed(text, &mapped)?;
        Ok(lost)
    }

    pub fn tree(&self, hop: Direction, text: &mut NbtTag) -> u64 {
        match hop {
            Direction::Down => self.down(text, TextPlace::Lenient),
            Direction::Up => self.up_forms(text),
        }
    }

    fn down(&self, text: &mut NbtTag, place: TextPlace) -> u64 {
        let mut lost = 0;
        self.walk(text, place, &mut lost);
        lost
    }

    pub(crate) fn optional_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        if *e.read::<u8>()?.value() == 0 {
            return Ok(0);
        }
        let text = e.read::<NetworkTag>()?;
        self.text(e, &text)
    }

    fn map_nbt(
        &self,
        span: &[u8],
        map: impl FnOnce(&Self, &mut NbtTag, &mut u64),
    ) -> Result<(NbtTag, u64), TranslateError> {
        let mut rest = span;
        let mut tag = NbtTag::decode(&mut rest).map_err(|_| MALFORMED)?;
        let mut lost = 0;
        map(self, &mut tag, &mut lost);
        Ok((tag, lost))
    }

    fn next_text(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let text = e.read::<NetworkTag>()?;
        self.text(e, &text)
    }

    pub(crate) fn dialog_nbt(&self, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
        let dialog = e.read::<NetworkTag>()?;
        let (mapped, lost) = self.map_nbt(dialog.bytes(), |nbt_rules, tag, lost| {
            if let NbtTag::Compound(dialog) = tag {
                nbt_rules.dialog(dialog, lost);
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
        let lost = self.down(&mut tag, TextPlace::Lenient);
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

    fn walk(&self, tag: &mut NbtTag, place: TextPlace, lost: &mut u64) {
        match tag {
            NbtTag::List(texts) => texts
                .items_mut()
                .iter_mut()
                .for_each(|text| self.walk(text, place, lost)),
            NbtTag::Compound(text) => {
                if self.objects == ObjectContent::Literal && literal_object(text) {
                    *lost = lost.saturating_add(1);
                }
                let mut removed = false;
                let mut silenced = false;
                for (name, child) in text.iter_mut() {
                    match (name, child) {
                        (EXTRA | WITH | SEPARATOR, child)
                        | (FALLBACK, child @ (NbtTag::Compound(_) | NbtTag::List(_))) => {
                            self.walk(child, place, lost);
                        }
                        (HOVER_EVENT, NbtTag::Compound(hover)) => {
                            removed |= self.hover(hover, place, lost).is_err();
                        }
                        (CLICK_EVENT, NbtTag::Compound(click)) => {
                            if self.removes_click(click.view()) {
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
                    text.retain(|name, _| name != CLICK_EVENT);
                    *lost = lost.saturating_add(1);
                }
                if removed {
                    text.retain(|name, _| name != HOVER_EVENT);
                    *lost = lost.saturating_add(1);
                }
                if let Some(events) = self.events {
                    *lost = lost.saturating_add(events(Direction::Down, text));
                }
            }
            _ => {}
        }
    }

    fn removes_click(&self, event: CompoundRef<'_>) -> bool {
        event.get_str(ACTION).is_some_and(|action| {
            self.removed_clicks
                .iter()
                .any(|click| same_key(click, &action))
        })
    }

    fn atlas(&self, atlas: &mut TagString) {
        let Some(row) = self.atlases.iter().find(|row| same_key(row.atlas, atlas)) else {
            return;
        };
        *atlas = row.substitute.into();
    }

    fn marks_rewrite(&self, place: StringPlace, string: StrRef<'_>) -> bool {
        let bytes = string.as_bytes();
        match place {
            StringPlace::Key if bytes == ATLAS.as_bytes() => !self.atlases.is_empty(),
            StringPlace::Key if bytes == CLICK_EVENT.as_bytes() => {
                !self.removed_clicks.is_empty() || self.events.is_some()
            }
            StringPlace::Key if OBJECT_KEYS.iter().any(|object| bytes == object.as_bytes()) => {
                self.objects == ObjectContent::Literal
            }
            StringPlace::Key => self.events.is_some() && bytes == HOVER_EVENT.as_bytes(),
            StringPlace::Value if bytes == SHOW_ITEM.as_bytes() => true,
            StringPlace::Value => {
                let bare = bare_key(bytes);
                bare == SHOW_DIALOG.as_bytes()
                    || KeySubstitute::named(self.keys, bare)
                        .iter()
                        .any(|row| row.registry == ENTITY_TYPE)
            }
        }
    }

    fn hover(
        &self,
        hover: &mut NbtCompound,
        place: TextPlace,
        lost: &mut u64,
    ) -> Result<(), Refused> {
        let action = match hover.get_str(ACTION).as_deref() {
            Some(SHOW_ITEM) => Action::Item,
            Some(SHOW_ENTITY) => Action::Entity,
            Some(SHOW_TEXT) => Action::Text,
            _ => return Ok(()),
        };
        if action == Action::Item {
            return self.item(hover, lost);
        }
        if action == Action::Entity && place == TextPlace::Strict && !names_entity(hover.view()) {
            return Err(Refused);
        }
        for (name, child) in hover.iter_mut() {
            match (action, name, child) {
                (Action::Entity, ID, NbtTag::String(key)) => self.key(ENTITY_TYPE, key),
                (Action::Entity, NAME, text) | (Action::Text, VALUE, text) => {
                    self.walk(text, place, lost);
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
        if let NbtTag::Compound(walked) = tag {
            *stack = walked;
        }
        walked.map_err(|_| Refused)?;
        Ok(walker.lost)
    }

    #[must_use]
    pub fn json(&self, text: &mut NbtTag) -> Option<u64> {
        self.json_at(text, TextPlace::Lenient)
    }

    fn json_at(&self, text: &mut NbtTag, place: TextPlace) -> Option<u64> {
        remove_hovers(text, HOVER_EVENT);
        let lost = self.down(text, place);
        *text = NbtTag::from(text_to_json(&*text).ok()?);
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
        SavedSink::stack(&mut walker, Some(item), components);
        walk_components(source.stacks, components, source, &mut walker);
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
        walker.lose(self.convert_component(hop, converted, tag)?);
        walk_saved(source.stacks, root, tag, source, &mut walker).map_err(|_| Refused)?;
        Ok(walker.lost)
    }

    pub fn debug_stick(&self, hop: Direction, state: &mut NbtTag) -> Result<u64, Refused> {
        let place = Some(Place::Component(DataComponentType::DebugStickState));
        let converted = self.convert(hop, place, state)?;
        let filtered = filter_debug_stick(self.keys, self.blocks, hop, state);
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

    pub(crate) fn walks_typed_data(&self, component: DataComponentType) -> bool {
        !matches!(self.typed, TypedData::Kept) && holds_entity_nbt(component)
    }

    pub(crate) fn convert_component(
        &self,
        hop: Direction,
        place: Option<Place>,
        value: &mut NbtTag,
    ) -> Result<u64, Refused> {
        let converted = self.convert(hop, place, value)?;
        let typed = matches!(place, Some(Place::Component(kind)) if self.walks_typed_data(kind));
        let walked = match (typed, self.typed, hop) {
            (true, TypedData::Walked, _) => self.saved_data(hop, value),
            (true, TypedData::WalkedBy(rules), _) => rules.saved_data(hop, value),
            (true, TypedData::UpForms, Direction::Up) => self.up_forms(value),
            _ => 0,
        };
        Ok(converted.saturating_add(walked))
    }

    pub fn body(&self, hop: Direction, tag: &mut NbtTag) -> u64 {
        self.body_at(hop, tag, Position::FullKeys)
    }

    pub fn saved_data(&self, hop: Direction, tag: &mut NbtTag) -> u64 {
        self.body_at(hop, tag, Position::Entity)
    }

    fn body_at(&self, hop: Direction, tag: &mut NbtTag, position: Position) -> u64 {
        match hop {
            Direction::Down => self.body_value(
                tag,
                self.preference(""),
                position,
                &mut |compound, position| self.compound_at(compound, position),
            ),
            Direction::Up => self.up_forms(tag),
        }
    }

    pub fn body_compound(&self, compound: &mut NbtCompound) -> u64 {
        self.compound_at(compound, Position::FullKeys)
    }

    pub fn saved_compound(&self, compound: &mut NbtCompound) -> u64 {
        self.compound_at(compound, Position::Entity)
    }

    pub fn apply_blocks(&self, compound: &mut NbtCompound, position: Position) {
        if position == Position::State
            || !compound
                .get_str(STATE_NAME)
                .as_deref()
                .is_some_and(is_short)
        {
            apply_block_rules(compound, self.blocks);
        }
    }

    fn compound_at(&self, compound: &mut NbtCompound, position: Position) -> u64 {
        let converted = self.apply_fields(Direction::Down, compound);
        let literal = self.objects == ObjectContent::Literal && literal_object(compound);
        self.apply_blocks(compound, position);
        let fields = position.fields(compound.view());
        let item = compound
            .get(COMPONENTS)
            .and(compound.get_str(ID))
            .map(Cow::into_owned)
            .unwrap_or_default();
        let mut dropped = converted.saturating_add(u64::from(literal));
        compound.retain(|name, child| {
            if same_key(LOCK, name) {
                return self.keeps_lock(Direction::Down, child, &mut dropped);
            }
            if let NbtTag::Compound(components) = child
                && name == COMPONENTS
            {
                dropped =
                    dropped.saturating_add(self.components(Direction::Down, &item, components));
                return true;
            }
            if let NbtTag::Compound(predicates) = child
                && name == PREDICATES
            {
                dropped = dropped.saturating_add(self.tests_down(predicates));
            }
            if let NbtTag::String(atlas) = child
                && name == ATLAS
                && !self.atlases.is_empty()
            {
                self.atlas(atlas);
                return true;
            }
            if self.keeps_kept_value(name) {
                return true;
            }
            if let Some(lost) = self.body_text(name, child) {
                dropped = dropped.saturating_add(lost);
                return true;
            }
            let at = if name == PREDICATES {
                Position::FullKeys
            } else {
                fields(name, child.view())
            };
            dropped = dropped.saturating_add(self.body_field(name, child, at, &mut |inner, at| {
                self.compound_at(inner, at)
            }));
            true
        });
        dropped
    }

    fn keeps_kept_value(&self, name: &str) -> bool {
        self.typed_fields == TypedFields::Kept && holds_text(&KEPT_VALUES, name)
    }

    fn body_text(&self, name: &str, child: &mut NbtTag) -> Option<u64> {
        let message = name == DESCRIPTION
            && matches!(child, NbtTag::Compound(message) if message.contains_key(CONTENTS));
        if holds_text(&TEXT_FIELDS, name) && !message {
            return Some(self.tree(Direction::Down, child));
        }
        if !holds_text(&TEXT_LISTS, name) {
            return None;
        }
        let NbtTag::List(texts) = child else {
            return Some(0);
        };
        Some(
            texts
                .items_mut()
                .iter_mut()
                .map(|text| self.tree(Direction::Down, text))
                .fold(0, u64::saturating_add),
        )
    }

    pub fn body_field(
        &self,
        name: &str,
        child: &mut NbtTag,
        at: Position,
        compound: &mut impl FnMut(&mut NbtCompound, Position) -> u64,
    ) -> u64 {
        if never_changes(name) {
            return 0;
        }
        let hint = self.preference(name);
        match child {
            NbtTag::String(_) if holds_text(&TEXT_FIELDS, name) => return 0,
            NbtTag::List(list)
                if name == WITH || name == EXTRA || holds_text(&TEXT_LISTS, name) =>
            {
                return list
                    .items_mut()
                    .iter_mut()
                    .filter(|child| !matches!(child, NbtTag::String(_)))
                    .map(|child| self.body_value(child, hint, at, compound))
                    .fold(0, u64::saturating_add);
            }
            _ => {}
        }
        let NbtTag::String(key) = child else {
            return self.body_value(child, hint, at, compound);
        };
        if let Some((rule, older)) = self.sounds() {
            if name == SOUND_ID {
                if rule.sound_id == SoundIdKey::Substitute {
                    self.map_key(hint, at, key);
                }
                return 0;
            }
            if source_only_sound(older, key) {
                *child = direct_sound(core::mem::take(key));
                return rule.degraded;
            }
        }
        self.map_key(hint, at, key);
        0
    }

    fn body_value(
        &self,
        tag: &mut NbtTag,
        hint: Option<&KeyPreference>,
        at: Position,
        compound: &mut impl FnMut(&mut NbtCompound, Position) -> u64,
    ) -> u64 {
        match tag {
            NbtTag::Compound(inner) => compound(inner, at),
            NbtTag::List(list) => self.body_list(list.items_mut(), hint, at, compound),
            NbtTag::String(key) => {
                let degraded = match self.sounds() {
                    Some((rule, older))
                        if rule.lists == ListSounds::PerString && source_only_sound(older, key) =>
                    {
                        *tag = direct_sound(core::mem::take(key));
                        return rule.degraded;
                    }
                    _ => 0,
                };
                self.map_key(hint, at, key);
                degraded
            }
            _ => 0,
        }
    }

    fn body_list(
        &self,
        list: &mut [NbtTag],
        hint: Option<&KeyPreference>,
        at: Position,
        compound: &mut impl FnMut(&mut NbtCompound, Position) -> u64,
    ) -> u64 {
        let hint = hint.filter(|preference| preference.reach == Reach::ValueAndList);
        let direct = self.sounds().is_some_and(|(rule, older)| {
            rule.lists == ListSounds::AnyDirectsAll
                && list.iter().any(
                    |child| matches!(child, NbtTag::String(key) if source_only_sound(older, key)),
                )
        });
        let mut degraded = 0u64;
        for child in list {
            let lost = match child {
                NbtTag::String(key) if direct => {
                    self.map_key(hint, at, key);
                    *child = direct_sound(core::mem::take(key));
                    0
                }
                _ => self.body_value(child, hint, at, compound),
            };
            degraded = degraded.saturating_add(lost);
        }
        degraded
    }

    fn sounds(&self) -> Option<(SoundRule, Schema)> {
        let older = Schema::of(self.layouts?.older.protocol)?;
        Some((self.sound?, older))
    }

    pub(crate) fn preference(&self, field: &str) -> Option<&'static KeyPreference> {
        self.prefer
            .iter()
            .find(|row| row.field.is_none_or(|named| named == field))
    }

    fn map_key(&self, hint: Option<&KeyPreference>, at: Position, key: &mut TagString) {
        let id = matches!(at, Position::Id | Position::State | Position::Sherds);
        if !(key.starts_with(NAMESPACE) || id && is_short(key)) {
            return;
        }
        if let Some(substitute) = self.substitute(hint, key) {
            *key = substitute.into();
        }
    }

    pub(crate) fn substitute(
        &self,
        hint: Option<&KeyPreference>,
        key: &str,
    ) -> Option<&'static str> {
        let rows = KeySubstitute::rows(self.keys, key);
        let candidates = || {
            rows.iter()
                .filter(|row| row.registry != MAP_DECORATION_TYPE)
        };
        hint.and_then(|hint| candidates().find(|row| row.registry == hint.registry))
            .or_else(|| candidates().next())
            .map(|row| row.substitute)
    }

    fn cooldown(&self, value: &mut NbtTag) {
        let NbtTag::Compound(cooldown) = value else {
            return;
        };
        if let Some(NbtTag::String(group)) = cooldown.get_mut(COOLDOWN_GROUP)
            && let Some(substitute) = cooldown_group(self.keys, group)
        {
            *group = substitute.into();
        }
    }

    fn renamed(&self, hop: Direction, key: &str) -> Option<TagString> {
        if self.renames.is_empty() {
            return None;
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
        let removals = key.len().saturating_sub(name.len());
        Some(TagString::from(format!("{:!<removals$}{}", "", renamed?)))
    }

    pub(crate) fn up_text(&self, span: &[u8]) -> bool {
        if self.conversions.is_empty() && self.key_renames.is_empty() {
            return false;
        }
        let mut reacts = false;
        let read = NetworkTag::read_strings(&mut &*span, |place, string| {
            reacts = reacts || self.reacts_to(Direction::Up, place, string);
        });
        reacts || read.is_err()
    }

    #[must_use]
    pub(crate) fn reacts(&self, hop: Direction, tag: EncodedTag<'_>) -> bool {
        let mut reacts = false;
        tag.visit_strings(|place, string| {
            reacts = reacts || self.reacts_to(hop, place, string);
        });
        reacts
    }

    fn reacts_to(&self, hop: Direction, place: StringPlace, string: StrRef<'_>) -> bool {
        let Ok(text) = core::str::from_utf8(string.as_bytes()) else {
            return false;
        };
        same_key(LOCK, text)
            || text == COMPONENTS
            || hop == Direction::Up && (text == SHOW_ITEM || text == SHOW_ENTITY)
            || self.fields.iter().any(|row| (row.holds)(text))
            || hop == Direction::Down
                && (self.marks_rewrite(place, string)
                    || match place {
                        StringPlace::Key => self.reacts_to_key(text),
                        StringPlace::Value => self.reacts_to_value(text),
                    })
    }

    fn reacts_to_key(&self, key: &str) -> bool {
        key == PREDICATES
            || source_only_component(self.layouts, key.strip_prefix('!').unwrap_or(key))
            || source_only_in(self.layouts, KeyTable::EnvironmentAttribute, key)
    }

    fn reacts_to_value(&self, value: &str) -> bool {
        !KeySubstitute::named(self.keys, bare_key(value.as_bytes())).is_empty()
            || self
                .layouts
                .and_then(|pair| Schema::of(pair.older.protocol))
                .is_some_and(|older| source_only_sound(older, value))
            || block_rule(self.blocks, bare_key(value.as_bytes())).is_some()
            || source_only_in(self.layouts, KeyTable::BlockEntityType, value)
    }

    fn up_forms(&self, tag: &mut NbtTag) -> u64 {
        let mut lost = 0u64;
        match tag {
            NbtTag::List(list) => {
                for child in list.items_mut() {
                    lost = lost.saturating_add(self.up_forms(child));
                }
            }
            NbtTag::Compound(compound) => {
                lost = self
                    .events
                    .map_or(0, |events| events(Direction::Up, compound));
                lost = lost.saturating_add(self.apply_fields(Direction::Up, compound));
                let item = compound
                    .get(COMPONENTS)
                    .and(compound.get_str(ID))
                    .map(Cow::into_owned)
                    .unwrap_or_default();
                compound.retain(|name, child| {
                    if never_changes(name) {
                        return true;
                    }
                    if name == HOVER_EVENT {
                        return self.keeps_hover(child, &mut lost);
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

    fn keeps_hover(&self, event: &mut NbtTag, lost: &mut u64) -> bool {
        if let NbtTag::Compound(hover) = event {
            match hover.get_str(ACTION).as_deref() {
                Some(SHOW_ITEM) => {
                    let dropped = self.stack(Direction::Up, hover);
                    let Ok(dropped) = dropped else {
                        *lost = lost.saturating_add(1);
                        return false;
                    };
                    *lost = lost.saturating_add(dropped);
                    return true;
                }
                Some(SHOW_ENTITY) if !names_entity(hover.view()) => {
                    *lost = lost.saturating_add(1);
                    return false;
                }
                _ => {}
            }
        }
        *lost = lost.saturating_add(self.up_forms(event));
        true
    }

    fn apply_fields(&self, hop: Direction, compound: &mut NbtCompound) -> u64 {
        self.fields.iter().fold(0, |lost, row| {
            let held = compound.iter().any(|(key, value)| {
                (row.holds)(&key.as_str())
                    || matches!(value, TagRef::String(value) if (row.holds)(&value.as_str()))
            });
            if !held {
                return lost;
            }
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

    fn tests_down(&self, tests: &mut NbtCompound) -> u64 {
        let mut converted = 0u64;
        let removed = retain_entries(tests, |key, value| {
            if source_only_test(self.layouts, key) {
                return false;
            }
            let kind = DataComponentPredicateType::read(key).map(Place::Predicate);
            let lost = self.convert(Direction::Down, kind, value);
            lost.map(|lost| converted = converted.saturating_add(lost))
                .is_ok()
        });
        removed.saturating_add(converted)
    }

    fn click(&self, event: &mut NbtCompound, field: &str, lost: &mut u64) {
        if !event
            .get_str(field)
            .is_some_and(|action| same_key(SHOW_DIALOG, &action))
        {
            return;
        }
        for (name, child) in event.iter_mut() {
            if let (DIALOG, NbtTag::Compound(dialog)) = (name, child) {
                self.dialog(dialog, lost);
            }
        }
    }

    fn dialog(&self, dialog: &mut NbtCompound, lost: &mut u64) {
        dialog.retain(|name, child| {
            match name {
                TITLE | EXTERNAL_TITLE => self.walk(child, TextPlace::Strict, lost),
                BODY => return self.dialog_body(child, lost),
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

    fn dialog_body(&self, body: &mut NbtTag, lost: &mut u64) -> bool {
        match body {
            NbtTag::Compound(element) => self.element(element, lost),
            NbtTag::List(elements) => {
                elements
                    .items_mut()
                    .retain_mut(|element| self.dialog_body(element, lost));
                true
            }
            _ => true,
        }
    }

    fn element(&self, element: &mut NbtCompound, lost: &mut u64) -> bool {
        let dropped = *lost;
        for (name, child) in element.iter_mut() {
            match (name, child) {
                (CONTENTS, text) => self.walk(text, TextPlace::Strict, lost),
                (mcrs_minecraft_item::dialog_field::ITEM, NbtTag::Compound(item)) => {
                    if self.item(item, lost).is_err() {
                        *lost = dropped.saturating_add(1);
                        return false;
                    }
                }
                (DESCRIPTION, NbtTag::Compound(message)) if message.contains_key(CONTENTS) => {
                    self.element(message, lost);
                }
                (DESCRIPTION, text) => self.walk(text, TextPlace::Strict, lost),
                _ => {}
            }
        }
        true
    }

    fn input(&self, input: &mut NbtCompound, lost: &mut u64) {
        for (name, child) in input.iter_mut() {
            match name {
                LABEL => self.walk(child, TextPlace::Strict, lost),
                OPTIONS => each(child, |option| {
                    for (name, display) in option.iter_mut() {
                        if name == DISPLAY {
                            self.walk(display, TextPlace::Strict, lost);
                        }
                    }
                }),
                _ => {}
            }
        }
    }

    fn button(&self, button: &mut NbtCompound, lost: &mut u64) {
        for (name, child) in button.iter_mut() {
            match (name, child) {
                (LABEL | TOOLTIP, text) => self.walk(text, TextPlace::Strict, lost),
                (ACTION, NbtTag::Compound(action)) => self.click(action, TYPE, lost),
                _ => {}
            }
        }
    }

    fn key(&self, registry: &str, key: &mut TagString) {
        if let Some(row) = KeySubstitute::of(self.keys, key, registry) {
            *key = row.substitute.into();
        }
    }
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
        let source = match hop {
            Direction::Down => pair.older,
            Direction::Up => pair.newer,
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

    fn drop_unheld_removals(&self, components: &mut NbtCompound) -> u64 {
        let held = |layouts: &Layouts, key: &str| {
            let names = layouts.data_component_types.names();
            names.iter().any(|held| same_key(held, key))
        };
        retain_entries(components, |name, _| {
            if !name.starts_with('!') {
                return true;
            }
            let renamed = self.rules.renamed(self.hop, name);
            renamed
                .as_deref()
                .unwrap_or(name)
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
                if table == NameTable::DataComponentType
                    && let NbtTag::String(key) = name
                    && let Some(renamed) = self.rules.renamed(Direction::Down, key)
                {
                    *key = renamed;
                }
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
                let registry = table.registry();
                if let Some(row) = KeySubstitute::rows(self.rules.key_renames, key)
                    .iter()
                    .find(|row| registry == row.registry)
                {
                    *key = row.substitute.into();
                }
            }
        }
        Ok(())
    }

    fn keeps(&mut self, table: NameTable, member: TagRef<'_>) -> bool {
        let TagRef::String(key) = member else {
            return true;
        };
        let key = &*key.as_str();
        let renamed = |row: &(DataComponentType, &str)| same_key(row.0.as_static_str(), key);
        let kept = self.hop == Direction::Up
            || KeySubstitute::of(self.rules.keys, key, table.registry()).is_some()
            || table == NameTable::DataComponentType && self.rules.renames.iter().any(renamed)
            || !source_only_name(self.rules.layouts, table, key);
        if !kept && table != NameTable::DataComponentType {
            self.lose(1);
        }
        kept
    }

    fn text(&mut self, text: &mut NbtTag, place: TextPlace) -> Result<(), ShapeError> {
        match (self.hop, self.rules.texts) {
            (Direction::Down, TextForm::Json { .. }) if self.json => {
                let lost = self
                    .rules
                    .json_at(text, place)
                    .ok_or(ShapeError::Malformed)?;
                self.lose(lost);
            }
            (Direction::Down, _) => self.rules.walk(text, place, &mut self.lost),
            (Direction::Up, TextForm::Json { read_json, .. }) if self.json => {
                let lost = read_json(text);
                self.lose(lost);
            }
            (Direction::Up, _) => {
                let lost = self.rules.tree(Direction::Up, text);
                self.lose(lost);
            }
        }
        Ok(())
    }

    fn component_key(&mut self, name: &str) -> Option<TagString> {
        self.rules.renamed(self.hop, name)
    }

    fn predicate(&mut self, id: u16, value: &mut NbtTag) -> bool {
        self.json = false;
        let kind = self
            .source
            .data_component_predicate_types
            .key(u32::from(id));
        self.converts_predicate(kind, value)
    }

    fn component_predicate(&mut self, name: &str, value: &mut NbtTag) -> bool {
        self.json = false;
        self.converts_predicate(DataComponentPredicateType::read(name), value)
    }

    fn stack(&mut self, item: Option<&str>, components: &mut NbtCompound) {
        if let Some(stack) = self.rules.stack {
            let lost = stack(self.hop, item, components);
            self.lose(lost);
        }
        let Some(item) = item else {
            return;
        };
        if self.hop == Direction::Up {
            let lost = self.drop_unheld_removals(components);
            self.lose(lost);
            return;
        }
        components.rename_keys(|name, _| self.component_key(name));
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
        let place = component.map(Place::Component);
        if self.hop == Direction::Down && component == Some(DataComponentType::UseCooldown) {
            self.rules.cooldown(value);
        }
        let converted = if stick {
            self.rules.debug_stick(self.hop, value)
        } else {
            self.rules.convert_component(self.hop, place, value)
        };
        self.lose(converted.map_err(|Refused| ShapeError::Malformed)?);
        Ok(())
    }

    fn losses(&self) -> u64 {
        self.lost
    }

    fn set_losses(&mut self, losses: u64) {
        self.lost = losses;
    }
}

fn each(tag: &mut NbtTag, mut visit: impl FnMut(&mut NbtCompound)) {
    match tag {
        NbtTag::Compound(compound) => visit(compound),
        NbtTag::List(list) => {
            for element in list.items_mut() {
                if let NbtTag::Compound(compound) = element {
                    visit(compound);
                }
            }
        }
        _ => {}
    }
}

fn each_text(tag: &mut NbtTag, visit: &mut impl FnMut(&mut NbtCompound)) {
    match tag {
        NbtTag::List(texts) => texts
            .items_mut()
            .iter_mut()
            .for_each(|text| each_text(text, visit)),
        NbtTag::Compound(text) => {
            for (name, child) in text.iter_mut() {
                if matches!(name, EXTRA | WITH | SEPARATOR | FALLBACK) {
                    each_text(child, visit);
                }
            }
            visit(text);
        }
        _ => {}
    }
}

fn names_entity(hover: CompoundRef<'_>) -> bool {
    hover
        .get_str(ID)
        .is_some_and(|id| ResourceLocation::parse(&id).is_some())
        && valid_uuid(hover.get(UUID))
}

fn valid_uuid(value: Option<TagRef<'_>>) -> bool {
    match value {
        Some(TagRef::IntArray(ints)) => ints.len() == UUID_INTS,
        Some(TagRef::List(ints)) => {
            ints.len() == UUID_INTS && ints.iter().all(|int| matches!(int, TagRef::Int(_)))
        }
        Some(TagRef::String(text)) => parse_hyphenated_uuid(&text.as_str()).is_some(),
        _ => false,
    }
}

pub fn remove_hovers(text: &mut NbtTag, hover: &str) {
    each_text(text, &mut |text| {
        text.retain(|name, _| name != hover);
    });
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
    let has = |key: &str| text.contains_key(key);
    let object = match text.get_str(TYPE) {
        Some(kind) => kind == OBJECT,
        None => {
            OBJECT_KEYS.iter().any(|key| has(key)) && !OTHER_CONTENTS.iter().any(|key| has(key))
        }
    };
    if !object {
        return false;
    }
    let label = match (text.get_str(SPRITE), text.get(PLAYER)) {
        (Some(sprite), _) => sprite,
        (None, Some(TagRef::String(name))) => name.as_str(),
        (None, Some(TagRef::Compound(profile))) => profile.get_str(NAME).unwrap_or_default(),
        _ => Cow::default(),
    };
    let label = format!("[{label}]");
    text.retain(|name, _| !OBJECT_FIELDS.contains(&name));
    text.insert(TEXT, label);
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
    pub degraded: u64,
    pub lists: ListSounds,
    pub sound_id: SoundIdKey,
}

const TEXT_FIELDS: [&str; 17] = [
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
    FALLBACK,
    CONTENTS,
    EXTERNAL_TITLE,
    LABEL,
    TOOLTIP,
    DISPLAY,
];
const TEXT_LISTS: [&str; 2] = ["messages", "filtered_messages"];

#[must_use]
fn holds_text(fields: &[&str], name: &str) -> bool {
    fields.iter().any(|field| same_key(field, name))
}

fn filter_debug_stick(
    table: &[KeySubstitute],
    blocks: &[BlockRule],
    direction: Direction,
    state: &mut NbtTag,
) -> u64 {
    let NbtTag::Compound(state) = state else {
        return 0;
    };
    retain_entries(state, |block, property| {
        direction == Direction::Up
            || !source_only_block(table, block)
                && !source_only_property(blocks, block, property.view())
    })
}

fn source_only_block(table: &[KeySubstitute], block: &str) -> bool {
    KeySubstitute::rows(table, block)
        .iter()
        .any(|row| row.registry == BLOCK && row.key != row.substitute)
}

fn source_only_property(blocks: &[BlockRule], block: &str, property: TagRef<'_>) -> bool {
    let TagRef::String(property) = property else {
        return false;
    };
    let block = full_key(block);
    blocks
        .binary_search_by_key(&block.as_str(), |rule| rule.block)
        .ok()
        .and_then(|at| blocks.get(at))
        .is_some_and(|rule| rule.dropped.contains(&&*property.as_str()))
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
        *key = row.substitute.into();
    }
}

#[must_use]
pub fn full_key(key: &str) -> String {
    ResourceLocationBuf::read(key).map_or_else(|_| key.to_string(), |name| name.to_string())
}
