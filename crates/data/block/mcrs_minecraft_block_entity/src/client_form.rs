use std::collections::BTreeMap;

use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_item::canonical_component;
use mcrs_minecraft_item::dialog::Dialog;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape_codec::InternedNames;
use mcrs_minecraft_item_stack_saved::{read_saved, write_saved};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{from_tag, nbt_int_array, to_nbt_compound, to_nbt_tag};
use mcrs_minecraft_profile::Profile;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::ResolveError;
use mcrs_minecraft_text::{DialogRef, ItemHover, Text as Component, TextMap};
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
    SpawnData,
    Profile,
    Patterns,
    Sherds,
    Components,
    Stack,
    Stacks,
    SharedData,
    InstanceData,
    Errors,
    Ints(usize),
}

impl Form {
    pub(crate) fn client(self, tag: &NbtTag) -> Option<NbtTag> {
        match (self, tag) {
            (Form::Scalar, NbtTag::Compound(_) | NbtTag::List(_)) => None,
            (Form::Scalar, _) => Some(tag.clone()),
            (Form::Location, NbtTag::String(text)) => location(text).map(NbtTag::String),
            (Form::Text, _) => text(tag),
            (Form::Side, NbtTag::Compound(held)) => side(held),
            (Form::BlockState, NbtTag::String(_)) => Some(tag.clone()),
            (Form::BlockState, _) => rewritten::<BlockState>(tag),
            (Form::SpawnData, _) => rewritten::<SpawnDataForm>(tag),
            (Form::Profile, _) => rewritten::<Profile>(tag),
            (Form::Patterns, NbtTag::List(layers)) => Some(NbtTag::List(
                layers.iter().filter_map(pattern_layer).collect(),
            )),
            (Form::Sherds, NbtTag::Compound(sides)) => Some(NbtTag::Compound(sherds(sides))),
            (Form::Sherds, _) => component(DataComponentType::PotDecorations, tag),
            (Form::Components, NbtTag::Compound(held)) => Some(NbtTag::Compound(components(held))),
            (Form::Stack, _) => stack(tag),
            (Form::Stacks, NbtTag::List(stacks)) => {
                Some(NbtTag::List(stacks.iter().filter_map(stack).collect()))
            }
            (Form::SharedData, _) => rewritten::<SharedData>(tag),
            (Form::InstanceData, _) => rewritten::<InstanceData>(tag),
            (Form::Errors, NbtTag::List(errors)) => Some(NbtTag::List(
                errors
                    .iter()
                    .filter_map(rewritten::<InstanceError>)
                    .collect(),
            )),
            (Form::Ints(len), _) => from_tag::<Vec<i32>>(tag.clone())
                .ok()
                .filter(|ints| ints.len() == len)
                .map(NbtTag::IntArray),
            _ => None,
        }
    }
}

fn rewritten<T: Serialize + DeserializeOwned>(tag: &NbtTag) -> Option<NbtTag> {
    to_nbt_tag(&from_tag::<T>(tag.clone()).ok()?).ok()
}

fn location(text: &str) -> Option<String> {
    ResourceLocation::read(text)
        .ok()
        .map(|location| location.to_string())
}

struct KnownHovers;

impl TextMap<ItemHover, ItemHover> for KnownHovers {
    fn item(&self, item: &ItemHover) -> Result<ItemHover, ResolveError> {
        Ok(ItemHover {
            id: item.id.clone(),
            count: item.count,
            components: components(&item.components),
        })
    }

    fn entity(
        &self,
        entity: &mcrs_minecraft_resource::ResourceLocationBuf,
    ) -> Result<mcrs_minecraft_resource::ResourceLocationBuf, ResolveError> {
        Ok(entity.clone())
    }

    fn dialog(&self, dialog: &DialogRef) -> Result<DialogRef, ResolveError> {
        match dialog {
            DialogRef::Reference(id) => Ok(DialogRef::Reference(id.clone())),
            DialogRef::Inline(held) => known_dialog(held)
                .map(DialogRef::Inline)
                .ok_or_else(|| ResolveError::new("not a dialog")),
        }
    }
}

fn known_dialog(held: &NbtCompound) -> Option<NbtCompound> {
    let read = |held| from_tag::<Dialog<Named>>(NbtTag::Compound(held));
    let dialog = read(held.clone())
        .or_else(|_| {
            let mut valid = held.clone();
            valid.child_tags.retain(|(key, value)| {
                if key == "type" {
                    return true;
                }
                let mut alone = NbtCompound::new();
                if let Some(kind) = held.get("type") {
                    alone.put("type", kind.clone());
                }
                alone.put(key, value.clone());
                !matches!(read(alone), Err(error) if !error.to_string().contains("missing field"))
            });
            read(valid)
        })
        .ok()?;
    to_nbt_compound(&dialog).ok()
}

fn text(tag: &NbtTag) -> Option<NbtTag> {
    if let NbtTag::String(_) = tag {
        return Some(tag.clone());
    }
    let known = |tag| from_tag::<Component>(tag).ok()?.map(&KnownHovers).ok();
    let component = match known(tag.clone()) {
        Some(component) => component,
        None => known(readable(tag.clone(), |text| {
            text.map(&KnownHovers).is_ok()
        })?)?,
    };
    to_nbt_tag(&component).ok()
}

fn side(held: &NbtCompound) -> Option<NbtTag> {
    let mut side = SignText::read(held);
    let lines = side.messages.iter_mut().chain(
        side.filtered_messages
            .iter_mut()
            .flat_map(|lines| lines.iter_mut()),
    );
    for line in lines {
        if let Text::Rich(rich) = line {
            *line = text(rich).map_or_else(|| Text::Plain(String::new()), Text::from);
        }
    }
    to_nbt_tag(&side).ok()
}

fn component(kind: DataComponentType, value: &NbtTag) -> Option<NbtTag> {
    canonical_component(kind.as_static_str(), value).map(|(_, value)| value)
}

fn pattern_layer(layer: &NbtTag) -> Option<NbtTag> {
    let alone = NbtTag::List(vec![layer.clone()]);
    match component(DataComponentType::BannerPatterns, &alone)? {
        NbtTag::List(layers) => layers.into_iter().next(),
        _ => None,
    }
}

fn sherds(sides: &NbtCompound) -> NbtCompound {
    let mut known = NbtCompound::new();
    for (name, sherd) in &sides.child_tags {
        let mut alone = NbtCompound::new();
        alone.put(name, sherd.clone());
        if let Some(NbtTag::Compound(written)) =
            component(DataComponentType::PotDecorations, &NbtTag::Compound(alone))
        {
            for (name, sherd) in written.child_tags {
                known.put(&name, sherd);
            }
        }
    }
    known
}

fn components(held: &NbtCompound) -> NbtCompound {
    let mut known = NbtCompound::new();
    for (key, value) in &held.child_tags {
        if let Some((key, value)) = canonical_component(key, value) {
            known.put(&key, value);
        }
    }
    known
}

fn stack(tag: &NbtTag) -> Option<NbtTag> {
    let NbtTag::Compound(held) = tag else {
        return None;
    };
    let mut bare = NbtCompound::new();
    for key in ["id", "count"] {
        if let Some(value) = held.get(key) {
            bare.put(key, value.clone());
        }
    }
    let names = InternedNames::default();
    let mut written = write_saved(&read_saved(&bare, &names).ok()?, &names).ok()?;
    if let Some(NbtTag::Compound(patch)) = held.get("components") {
        let patch = components(patch);
        if !patch.is_empty() {
            written.put_component("components", patch);
        }
    }
    match held.get("Slot") {
        None => {}
        Some(slot @ NbtTag::Byte(_)) => written.put("Slot", slot.clone()),
        Some(_) => return None,
    }
    Some(NbtTag::Compound(written))
}

fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    <NbtTag as Deserialize>::deserialize(deserializer).map(|tag| from_tag(tag).ok())
}

#[derive(Serialize, Deserialize)]
struct SpawnDataForm {
    entity: NbtCompound,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    custom_spawn_rules: Option<SpawnRules>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    equipment: Option<Equipment>,
}

#[derive(Serialize, Deserialize)]
struct SpawnRules {
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    block_light_limit: Option<LightLimit>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    sky_light_limit: Option<LightLimit>,
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum LightLimit {
    One(i32),
    Listed([i32; 2]),
    Bounds {
        min_inclusive: i32,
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

#[derive(Serialize, Deserialize)]
struct Equipment {
    loot_table: String,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    slot_drop_chances: Option<DropChances>,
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

#[derive(Serialize, Deserialize)]
struct SharedData {
    #[serde(
        default,
        deserialize_with = "display_item",
        skip_serializing_if = "Option::is_none"
    )]
    display_item: Option<NbtTag>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    connected_players: Option<Vec<Uuid>>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    connected_particles_range: Option<f64>,
}

fn display_item<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<NbtTag>, D::Error> {
    let tag = <NbtTag as Deserialize>::deserialize(deserializer)?;
    let unknown_component = matches!(&tag, NbtTag::Compound(held) if held
    .get_compound("components")
    .is_some_and(|patch| patch.child_tags.iter().any(|(key, _)| {
        DataComponentType::read(key.strip_prefix('!').unwrap_or(key)).is_none()
    })));
    Ok(stack(&tag).filter(|_| !unknown_component))
}

#[derive(Serialize, Deserialize)]
struct InstanceData {
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    test: Option<String>,
    #[serde(default, serialize_with = "nbt_int_array")]
    size: [i32; 3],
    #[serde(default = "no_rotation")]
    rotation: String,
    #[serde(default)]
    ignore_entities: bool,
    #[serde(default = "cleared")]
    status: String,
    #[serde(
        default,
        deserialize_with = "optional_text",
        skip_serializing_if = "Option::is_none"
    )]
    error_message: Option<NbtTag>,
}

fn no_rotation() -> String {
    "none".to_owned()
}

fn cleared() -> String {
    "cleared".to_owned()
}

fn optional_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<NbtTag>, D::Error> {
    <NbtTag as Deserialize>::deserialize(deserializer).map(|tag| text(&tag))
}

#[derive(Serialize, Deserialize)]
struct InstanceError {
    #[serde(serialize_with = "nbt_int_array")]
    pos: [i32; 3],
    #[serde(deserialize_with = "required_text")]
    text: NbtTag,
}

fn required_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<NbtTag, D::Error> {
    optional_text(deserializer)?.ok_or_else(|| serde::de::Error::custom("not a text"))
}
