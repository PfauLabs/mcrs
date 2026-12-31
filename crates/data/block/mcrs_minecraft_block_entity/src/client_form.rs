use std::borrow::Cow;
use std::collections::BTreeMap;
use std::convert::Infallible;

use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_item::canonical_component;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{NameTable, ShapeError};
use mcrs_minecraft_item_shape_codec::{
    Dialog, InternedNames, MAX_NESTED_EVENTS, SavedSink, TextPlace, walk_components,
};
use mcrs_minecraft_item_stack_saved::read_slot;
use mcrs_minecraft_item_stack_saved::{read_saved, write_saved};
use mcrs_minecraft_nbt::TagString;
use mcrs_minecraft_nbt::{CompoundRef, ListRef, NbtCompound, NbtTag, TagRef};
use mcrs_minecraft_nbt_serde::{
    from_compound, from_tag, from_tag_ref, to_nbt_compound, to_nbt_tag,
};
use mcrs_minecraft_profile::Profile;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::ResolveError;
use mcrs_minecraft_text::{
    DialogRef, HoverEvent, ItemHover, Style, Text as Component, TextContent, TextMap, TextNode,
    TextTypes, TranslateArg,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::sign_text::readable;
use crate::{SignText, Text, Uuid};

#[derive(Clone, Copy)]
pub(crate) enum Form {
    Scalar,
    Location,
    Text,
    Side,
    BlockState,
    Compound,
    Patterns,
    Sherds,
    Components,
    Stack,
    Stacks(usize),
    DisplayItem,
    Ints(usize),
    Typed(fn(TagRef<'_>) -> Option<NbtTag>),
    Listed(fn(TagRef<'_>) -> Option<NbtTag>),
    Record(&'static [Field]),
    Records(&'static [Field]),
}

#[derive(Clone, Copy)]
pub(crate) struct Field {
    name: &'static str,
    form: Form,
    absent: Absent,
}

#[derive(Clone, Copy)]
enum Absent {
    Omitted,
    Refused,
    Filled(fn() -> NbtTag),
}

const fn optional(name: &'static str, form: Form) -> Field {
    Field {
        name,
        form,
        absent: Absent::Omitted,
    }
}

const fn required(name: &'static str, form: Form) -> Field {
    Field {
        name,
        form,
        absent: Absent::Refused,
    }
}

const fn filled(name: &'static str, form: Form, fill: fn() -> NbtTag) -> Field {
    Field {
        name,
        form,
        absent: Absent::Filled(fill),
    }
}

const STRING: Form = Form::Typed(rewritten::<String>);
const LIGHT_LIMIT: Form = Form::Typed(rewritten::<LightLimit>);

pub(crate) const PROFILE: Form = Form::Typed(rewritten::<Profile>);

pub(crate) const SPAWN_DATA: Form = Form::Record(&[
    required("entity", Form::Compound),
    optional(
        "custom_spawn_rules",
        Form::Record(&[
            optional("block_light_limit", LIGHT_LIMIT),
            optional("sky_light_limit", LIGHT_LIMIT),
        ]),
    ),
    optional(
        "equipment",
        Form::Record(&[
            required("loot_table", STRING),
            optional("slot_drop_chances", Form::Typed(rewritten::<DropChances>)),
        ]),
    ),
]);

pub(crate) const SHARED_DATA: Form = Form::Record(&[
    optional("display_item", Form::DisplayItem),
    optional("connected_players", Form::Listed(rewritten::<Uuid>)),
    optional("connected_particles_range", Form::Typed(rewritten::<f64>)),
]);

pub(crate) const INSTANCE_DATA: Form = Form::Record(&[
    optional("test", STRING),
    filled("size", Form::Ints(3), || NbtTag::from(vec![0; 3])),
    filled("rotation", STRING, || NbtTag::from("none")),
    filled("ignore_entities", Form::Typed(rewritten::<bool>), || {
        NbtTag::Byte(0)
    }),
    filled("status", STRING, || NbtTag::from("cleared")),
    optional("error_message", Form::Text),
]);

pub(crate) const INSTANCE_ERRORS: Form =
    Form::Records(&[required("pos", Form::Ints(3)), required("text", Form::Text)]);

impl Form {
    pub(crate) fn client(self, tag: TagRef<'_>, lost: &mut bool) -> Option<NbtTag> {
        let read = match (self, tag) {
            (Form::Scalar, TagRef::Compound(_) | TagRef::List(_)) => None,
            (Form::Scalar, _) => Some(tag.to_tag()),
            (Form::Location, TagRef::String(text)) => location(&text.as_str()).map(NbtTag::from),
            (Form::Text, _) => text(tag, lost, 0),
            (Form::Side, TagRef::Compound(held)) => side(held, lost),
            (Form::BlockState, _) => Some(tag.to_tag()),
            (Form::Compound, TagRef::Compound(_)) => Some(tag.to_tag()),
            (Form::Patterns, TagRef::List(layers)) => Some(listed(layers, lost, pattern_layer)),
            (Form::Sherds, TagRef::Compound(sides)) => Some(NbtTag::Compound(sherds(sides, lost))),
            (Form::Sherds, _) => component(DataComponentType::PotDecorations, tag, lost),
            (Form::Components, TagRef::Compound(held)) => {
                let kept = held
                    .iter()
                    .map(|(key, value)| (key.as_str(), value))
                    .filter(|(key, _)| !key.starts_with('!'));
                Some(NbtTag::Compound(components(kept, lost, 0)))
            }
            (Form::Stack, _) => stack(tag, lost).map(NbtTag::Compound),
            (Form::Stacks(slots), TagRef::List(stacks)) => Some(container(stacks, slots, lost)),
            (Form::DisplayItem, _) => display_item(tag, lost),
            (Form::Ints(len), _) => from_tag_ref::<Vec<i32>>(tag)
                .ok()
                .filter(|ints| ints.len() == len)
                .map(NbtTag::from),
            (Form::Typed(read), _) => read(tag),
            (Form::Listed(read), TagRef::List(items)) => {
                Some(listed(items, lost, |item, _| read(item)))
            }
            (Form::Record(fields), TagRef::Compound(held)) => record(fields, held, lost),
            (Form::Records(fields), TagRef::List(items)) => {
                Some(listed(items, lost, |item, lost| {
                    Form::Record(fields).client(item, lost)
                }))
            }
            _ => None,
        };
        *lost |= read.is_none();
        read
    }
}

fn listed(
    items: ListRef<'_>,
    lost: &mut bool,
    read: impl Fn(TagRef<'_>, &mut bool) -> Option<NbtTag>,
) -> NbtTag {
    NbtTag::List(
        items
            .iter()
            .filter_map(|item| {
                let read = read(item, lost);
                *lost |= read.is_none();
                read
            })
            .collect(),
    )
}

fn record(fields: &[Field], held: CompoundRef<'_>, lost: &mut bool) -> Option<NbtTag> {
    let mut known = NbtCompound::new();
    for field in fields {
        let read = held
            .get(field.name)
            .and_then(|value| field.form.client(value, lost));
        let value = match (read, field.absent) {
            (Some(value), _) => value,
            (None, Absent::Omitted) => continue,
            (None, Absent::Refused) => return None,
            (None, Absent::Filled(fill)) => fill(),
        };
        known.insert(field.name, value);
    }
    Some(NbtTag::Compound(known))
}

fn rewritten<T: Serialize + DeserializeOwned>(tag: TagRef<'_>) -> Option<NbtTag> {
    to_nbt_tag(&from_tag_ref::<T>(tag).ok()?).ok()
}

pub(crate) fn location(text: &str) -> Option<String> {
    ResourceLocation::read(text)
        .ok()
        .map(|location| location.to_string())
}

#[derive(Clone, Copy)]
struct KnownHovers {
    depth: u8,
}

impl KnownHovers {
    fn nested(self) -> Result<Self, ResolveError> {
        let depth = self
            .depth
            .checked_add(1)
            .filter(|depth| *depth <= MAX_NESTED_EVENTS)
            .ok_or_else(|| ResolveError::new("too many nested events"))?;
        Ok(Self { depth })
    }

    fn held_item(self, item: &ItemHover) -> MarkedItem {
        let mut lost = false;
        let held = item
            .components
            .iter()
            .map(|(key, value)| (key.as_str(), value));
        let components = components(held, &mut lost, self.depth);
        MarkedItem {
            hover: ItemHover {
                id: item.id.clone(),
                count: item.count,
                components,
            },
            lost,
        }
    }

    fn known_dialog(self, dialog: &DialogRef) -> Result<DialogRef, ResolveError> {
        match dialog {
            DialogRef::Reference(id) => Ok(DialogRef::Reference(id.clone())),
            DialogRef::Inline(held) => {
                let not_a_dialog = || ResolveError::new("not a dialog");
                let mut dialog = from_compound::<Dialog>(held).map_err(|_| not_a_dialog())?;
                let whole = WholeHovers(self.nested()?);
                dialog.map_texts(&whole, |item| whole.held_item(item))?;
                to_nbt_compound(&dialog)
                    .map(DialogRef::Inline)
                    .map_err(|_| not_a_dialog())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct MarkedItem {
    hover: ItemHover,
    lost: bool,
}

impl TextTypes for MarkedItem {
    type EntityKey = ResourceLocationBuf;
    type Dialog = DialogRef;
}

impl TextMap<ItemHover, MarkedItem> for KnownHovers {
    fn item(&self, item: &ItemHover) -> Result<MarkedItem, ResolveError> {
        Ok(self.nested()?.held_item(item))
    }

    fn entity(&self, entity: &ResourceLocationBuf) -> Result<ResourceLocationBuf, ResolveError> {
        Ok(entity.clone())
    }

    fn dialog(&self, dialog: &DialogRef) -> Result<DialogRef, ResolveError> {
        self.known_dialog(dialog)
    }
}

struct WholeHovers(KnownHovers);

impl WholeHovers {
    fn held_item(&self, item: &ItemHover) -> Result<ItemHover, ResolveError> {
        let known = self.0.held_item(item);
        if known.lost {
            return Err(ResolveError::new("not a component"));
        }
        Ok(known.hover)
    }
}

impl TextMap<ItemHover, ItemHover> for WholeHovers {
    fn item(&self, item: &ItemHover) -> Result<ItemHover, ResolveError> {
        WholeHovers(self.0.nested()?).held_item(item)
    }

    fn entity(&self, entity: &ResourceLocationBuf) -> Result<ResourceLocationBuf, ResolveError> {
        Ok(entity.clone())
    }

    fn dialog(&self, dialog: &DialogRef) -> Result<DialogRef, ResolveError> {
        self.0.known_dialog(dialog)
    }
}

struct Unmarked;

impl TextMap<MarkedItem, ItemHover> for Unmarked {
    fn item(&self, item: &MarkedItem) -> Result<ItemHover, ResolveError> {
        Ok(item.hover.clone())
    }

    fn entity(&self, entity: &ResourceLocationBuf) -> Result<ResourceLocationBuf, ResolveError> {
        Ok(entity.clone())
    }

    fn dialog(&self, dialog: &DialogRef) -> Result<DialogRef, ResolveError> {
        Ok(dialog.clone())
    }
}

fn kept(text: &Component, hovers: KnownHovers, lost: &mut bool) -> Component<MarkedItem> {
    let content = kept_content(&text.content, hovers, lost);
    let extra = text
        .extra
        .iter()
        .map(|child| kept(child, hovers, lost))
        .collect();
    let click_event = text.style.click_event.as_ref().and_then(|event| {
        let known = event.map(&hovers).ok();
        *lost |= known.is_none();
        known
    });
    let hover_event = text
        .style
        .hover_event
        .as_ref()
        .and_then(|event| kept_hover(event, hovers, lost));
    let style = Style {
        click_event,
        hover_event,
        shadow_color: text.style.shadow_color,
        insertion: text.style.insertion.clone(),
        font: text.style.font.clone(),
        ..text.style.formatting()
    };
    let mut known = Component::default();
    *known = TextNode {
        content,
        extra,
        style,
    };
    known
}

fn kept_content(
    content: &TextContent,
    hovers: KnownHovers,
    lost: &mut bool,
) -> TextContent<MarkedItem> {
    let mut nested = |text: &Component| kept(text, hovers, lost);
    match content {
        TextContent::Text { text } => TextContent::Text { text: text.clone() },
        TextContent::Translate {
            translate,
            fallback,
            with,
        } => TextContent::Translate {
            translate: translate.clone(),
            fallback: fallback.clone(),
            with: with
                .iter()
                .map(|arg| match arg {
                    TranslateArg::Bool(value) => TranslateArg::Bool(*value),
                    TranslateArg::Number(tag) => TranslateArg::Number(tag.clone()),
                    TranslateArg::Text(text) => TranslateArg::Text(nested(text)),
                })
                .collect(),
        },
        TextContent::Keybind { keybind } => TextContent::Keybind {
            keybind: keybind.clone(),
        },
        TextContent::ScoreboardValue { score } => TextContent::ScoreboardValue {
            score: score.clone(),
        },
        TextContent::EntityNames {
            selector,
            separator,
        } => TextContent::EntityNames {
            selector: selector.clone(),
            separator: separator.as_ref().map(nested),
        },
        TextContent::Nbt {
            nbt,
            interpret,
            plain,
            separator,
            source,
        } => TextContent::Nbt {
            nbt: nbt.clone(),
            interpret: *interpret,
            plain: *plain,
            separator: separator.as_ref().map(nested),
            source: source.clone(),
        },
        TextContent::Object { object, fallback } => TextContent::Object {
            object: object.clone(),
            fallback: fallback.as_ref().map(nested),
        },
    }
}

fn kept_hover(
    event: &HoverEvent<ItemHover>,
    hovers: KnownHovers,
    lost: &mut bool,
) -> Option<HoverEvent<MarkedItem>> {
    Some(match event {
        HoverEvent::ShowText { value } => HoverEvent::ShowText {
            value: kept(value, hovers, lost),
        },
        HoverEvent::ShowItem(item) => {
            let known = hovers.item(item).ok();
            *lost |= known.is_none();
            HoverEvent::ShowItem(Box::new(known?))
        }
        HoverEvent::ShowEntity { id, uuid, name } => HoverEvent::ShowEntity {
            id: id.clone(),
            uuid: *uuid,
            name: name.as_ref().map(|name| kept(name, hovers, lost)),
        },
    })
}

fn text(tag: TagRef<'_>, lost: &mut bool, depth: u8) -> Option<NbtTag> {
    if let TagRef::String(_) = tag {
        return Some(tag.to_tag());
    }
    let component = from_tag_ref::<Component>(tag).ok().or_else(|| {
        *lost = true;
        from_tag(readable(tag.to_tag())?).ok()
    })?;
    let marked = kept(&component, KnownHovers { depth }, lost);
    let Ok(()) = marked.try_for_each_style(&mut |style| {
        if let Some(HoverEvent::ShowItem(item)) = &style.hover_event {
            *lost |= item.lost;
        }
        Ok::<_, Infallible>(())
    });
    to_nbt_tag(&marked.map(&Unmarked).ok()?).ok()
}

fn side(held: CompoundRef<'_>, lost: &mut bool) -> Option<NbtTag> {
    let mut side = SignText::read(held);
    let lines = side.messages.iter_mut().chain(
        side.filtered_messages
            .iter_mut()
            .flat_map(|lines| lines.iter_mut()),
    );
    for line in lines {
        if let Text::Rich(rich) = line {
            *line =
                text(rich.view(), lost, 0).map_or_else(|| Text::Plain(String::new()), Text::from);
        }
    }
    to_nbt_tag(&side).ok()
}

fn component(kind: DataComponentType, value: TagRef<'_>, lost: &mut bool) -> Option<NbtTag> {
    let alone = [(Cow::Borrowed(kind.as_static_str()), value)];
    components(alone, lost, 0)
        .into_iter()
        .next_back()
        .map(|(_, value)| value)
}

fn pattern_layer(layer: TagRef<'_>, lost: &mut bool) -> Option<NbtTag> {
    let alone = NbtTag::from(vec![layer.to_tag()]);
    match component(DataComponentType::BannerPatterns, alone.view(), lost)? {
        NbtTag::List(layers) => layers.into_iter().next(),
        _ => None,
    }
}

fn sherds(sides: CompoundRef<'_>, lost: &mut bool) -> NbtCompound {
    let mut known = NbtCompound::new();
    for (name, sherd) in sides.iter() {
        let mut alone = NbtCompound::new();
        alone.insert(&*name.as_str(), sherd.to_tag());
        let alone = TagRef::Compound(alone.view());
        match component(DataComponentType::PotDecorations, alone, lost) {
            Some(NbtTag::Compound(written)) => {
                known.extend(written);
            }
            _ => *lost = true,
        }
    }
    known
}

fn components<'a>(
    held: impl IntoIterator<Item = (Cow<'a, str>, TagRef<'a>)>,
    lost: &mut bool,
    depth: u8,
) -> NbtCompound {
    let mut known = NbtCompound::new();
    for (key, value) in held {
        match canonical_component(&key, value) {
            Some((key, value)) => {
                known.insert(key, value);
            }
            None => *lost = true,
        }
    }
    let names = InternedNames::of(
        known.iter().map(|(key, _)| key.as_str()),
        known.iter().map(|(_, value)| value.into()),
    );
    let written = known.len();
    let mut texts = KnownTexts { depth, lost };
    walk_components(SHAPES, &mut known, &names, &mut texts);
    *lost |= known.len() != written;
    known
}

struct KnownTexts<'a> {
    depth: u8,
    lost: &'a mut bool,
}

impl SavedSink for KnownTexts<'_> {
    fn entry(&mut self, _: NameTable, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn keeps(&mut self, _: NameTable, _: TagRef<'_>) -> bool {
        true
    }

    fn text(&mut self, tag: &mut NbtTag, _: TextPlace) -> Result<(), ShapeError> {
        *tag = text(tag.view(), self.lost, self.depth).ok_or(ShapeError::Malformed)?;
        Ok(())
    }

    fn stack(&mut self, _: Option<&str>, _: &mut NbtCompound) {}

    fn component_key(&mut self, _: &str) -> Option<TagString> {
        None
    }

    fn predicate(&mut self, _: u16, _: &mut NbtTag) -> bool {
        true
    }

    fn component_predicate(&mut self, _: &str, _: &mut NbtTag) -> bool {
        true
    }

    fn component(&mut self, _: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }
}

const UNSENT_STACKS: [&str; 3] = ["Items", "Book", "RecordItem"];

pub(crate) fn undecoded_stack_key(name: &str, tag: TagRef<'_>) -> Option<&'static str> {
    let key = UNSENT_STACKS.into_iter().find(|key| *key == name)?;
    let decodes = |tag: TagRef<'_>| {
        let mut lost = false;
        stack(tag, &mut lost).is_some() && !lost
    };
    let all_decode = match tag {
        TagRef::List(stacks) => stacks.iter().all(decodes),
        single => decodes(single),
    };
    (!all_decode).then_some(key)
}

fn stack(tag: TagRef<'_>, lost: &mut bool) -> Option<NbtCompound> {
    let TagRef::Compound(held) = tag else {
        return None;
    };
    let mut bare = NbtCompound::new();
    for key in ["id", "count"] {
        if let Some(value) = held.get(key) {
            bare.insert(key, value.to_tag());
        }
    }
    let names = InternedNames::default();
    let mut written = write_saved(&read_saved(&bare, &names).ok()?, &names).ok()?;
    match held.get("components") {
        None => {}
        Some(TagRef::Compound(patch)) => {
            let patch = patch.iter().map(|(key, value)| (key.as_str(), value));
            let patch = components(patch, lost, 0);
            if !patch.is_empty() {
                written.insert("components", patch);
            }
        }
        Some(_) => *lost = true,
    }
    Some(written)
}

fn container(items: ListRef<'_>, slots: usize, lost: &mut bool) -> NbtTag {
    let mut held: Vec<(u8, NbtTag)> = Vec::new();
    for item in items.iter() {
        let Some((slot, stack)) = slotted(item, slots, lost) else {
            *lost = true;
            continue;
        };
        let before = held.len();
        held.retain(|(taken, _)| *taken != slot);
        *lost |= held.len() != before;
        held.push((slot, stack));
    }
    NbtTag::List(held.into_iter().map(|(_, stack)| stack).collect())
}

fn slotted(tag: TagRef<'_>, slots: usize, lost: &mut bool) -> Option<(u8, NbtTag)> {
    let TagRef::Compound(held) = tag else {
        return None;
    };
    let slot = match held.get("Slot").and_then(TagRef::as_number) {
        None => 0,
        Some(number) => read_slot(number)?,
    };
    if usize::from(slot) >= slots {
        return None;
    }
    let mut written = stack(tag, lost)?;
    written.insert("Slot", NbtTag::Byte(slot.cast_signed()));
    Some((slot, NbtTag::Compound(written)))
}

fn display_item(tag: TagRef<'_>, lost: &mut bool) -> Option<NbtTag> {
    let unknown =
        |key: &str| DataComponentType::read(key.strip_prefix('!').unwrap_or(key)).is_none();
    let unknown_component = matches!(tag, TagRef::Compound(held) if held
        .get_compound("components")
        .is_some_and(|patch| patch.iter().any(|(key, _)| unknown(&key.as_str()))));
    stack(tag, lost)
        .filter(|_| !unknown_component)
        .map(NbtTag::Compound)
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum LightLimit {
    One(#[serde(deserialize_with = "mcrs_minecraft_codec::strict")] i32),
    Listed(#[serde(deserialize_with = "mcrs_minecraft_codec::strict")] [i32; 2]),
    Bounds {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        min_inclusive: i32,
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        max_inclusive: i32,
    },
}

impl Serialize for LightLimit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            LightLimit::One(value) => value.serialize(serializer),
            LightLimit::Listed(range) => range.serialize(serializer),
            LightLimit::Bounds {
                min_inclusive,
                max_inclusive,
            } => [min_inclusive, max_inclusive].serialize(serializer),
        }
    }
}

#[data_value]
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum DropChances {
    Each(f32),
    PerSlot(#[serde(deserialize_with = "known_slots")] BTreeMap<String, f32>),
}

fn known_slots<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, f32>, D::Error> {
    let mut chances = BTreeMap::<String, f32>::deserialize(deserializer)?;
    chances.retain(|slot, _| from_tag::<EquipmentSlot>(NbtTag::from(slot.as_str())).is_ok());
    Ok(chances)
}
