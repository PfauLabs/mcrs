use std::fmt;

use mcrs_minecraft_codec::{Bounded, cut_int_value, int_value, is_default};
use mcrs_minecraft_data_value::{DataKind, DataValue};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::{ComponentPatchFile, InternedNames, Saved};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use serde::de::Error as _;
use serde::ser::{Error as _, SerializeMap};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub struct SavedItem {
    id: ResourceLocationBuf,
    count: Count,
    components: NbtCompound,
}

impl SavedItem {
    pub fn new(
        id: ResourceLocationBuf,
        count: Count,
        components: NbtCompound,
    ) -> Result<Self, SavedItemError> {
        if is_air(id.as_location()) {
            return Err(SavedItemError::AirItem);
        }
        Ok(Self {
            id,
            count,
            components: canonical(components)?,
        })
    }

    #[must_use]
    pub fn id(&self) -> &ResourceLocationBuf {
        &self.id
    }

    #[must_use]
    pub fn count(&self) -> Count {
        self.count
    }

    #[must_use]
    pub fn components(&self) -> &NbtCompound {
        &self.components
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SavedItemError {
    AirItem,
    CountOutOfRange,
    Component(String),
}

impl fmt::Display for SavedItemError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AirItem => formatter.write_str("Item must not be minecraft:air"),
            Self::CountOutOfRange => formatter.write_str("Value must be within range [1;99]"),
            Self::Component(key) => write!(formatter, "the component {key} does not read"),
        }
    }
}

impl core::error::Error for SavedItemError {}

#[derive(Deserialize)]
struct SavedItemRepr {
    id: ResourceLocationBuf,
    #[serde(default, deserialize_with = "stack_count")]
    count: Bounded<1, 99, 1>,
    #[serde(default)]
    components: ComponentPatchFile,
}

fn stack_count<'de, D: Deserializer<'de>>(d: D) -> Result<Bounded<1, 99, 1>, D::Error> {
    let count = if d.is_human_readable() {
        int_value(d)
    } else {
        cut_int_value(d)
    }?;
    Bounded::new(count).map_err(serde::de::Error::custom)
}

impl SavedItemRepr {
    fn item(self) -> Result<SavedItem, SavedItemError> {
        let count = u8::try_from(self.count.0)
            .ok()
            .and_then(Count::new)
            .ok_or(SavedItemError::CountOutOfRange)?;
        SavedItem::new(self.id, count, self.components.into_compound())
    }
}

#[derive(Serialize)]
struct SavedItemOut<'a> {
    id: &'a ResourceLocationBuf,
    #[serde(skip_serializing_if = "is_default")]
    count: Bounded<1, 99, 1>,
    #[serde(skip_serializing_if = "ShapedComponents::is_empty")]
    components: ShapedComponents<'a>,
}

impl Serialize for SavedItem {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SavedItemOut {
            id: &self.id,
            count: Bounded(i32::from(self.count.get())),
            components: ShapedComponents(&self.components),
        }
        .serialize(serializer)
    }
}

struct ShapedComponents<'a>(&'a NbtCompound);

impl ShapedComponents<'_> {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for ShapedComponents<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let names = interned_names(self.0);
        let mut bytes = Vec::new();
        let mut map = serializer.serialize_map(Some(self.0.child_tags.len()))?;
        for (key, value) in &self.0.child_tags {
            if key.starts_with(REMOVAL_MARKER) {
                map.serialize_entry(key, &NbtCompound::new())?;
                continue;
            }
            bytes.clear();
            let (_, saved) = shaped(key, value, &names, &mut bytes)
                .ok_or_else(|| S::Error::custom(SavedItemError::Component(key.clone())))?;
            map.serialize_entry(key, &saved)?;
        }
        map.end()
    }
}

const REMOVAL_MARKER: char = '!';

fn interned_names(components: &NbtCompound) -> InternedNames {
    let entries = &components.child_tags;
    InternedNames::of(
        entries.iter().map(|(key, _)| key.as_str()),
        entries.iter().map(|(_, value)| value.into()),
    )
}

fn canonical(components: NbtCompound) -> Result<NbtCompound, SavedItemError> {
    let names = interned_names(&components);
    let mut bytes = Vec::new();
    let mut child_tags: Vec<(String, NbtTag)> = Vec::with_capacity(components.child_tags.len());
    for (key, value) in &components.child_tags {
        bytes.clear();
        let entry = canonical_entry(key, value, &names, &mut bytes)
            .filter(|(canonical, _)| !child_tags.iter().any(|(known, _)| known == canonical))
            .ok_or_else(|| SavedItemError::Component(key.clone()))?;
        child_tags.push(entry);
    }
    Ok(NbtCompound { child_tags })
}

#[must_use]
pub fn canonical_component(key: &str, value: &NbtTag) -> Option<(String, NbtTag)> {
    let names = InternedNames::of([key], [value.into()]);
    canonical_entry(key, value, &names, &mut Vec::new())
}

fn canonical_entry(
    key: &str,
    value: &NbtTag,
    names: &InternedNames,
    bytes: &mut Vec<u8>,
) -> Option<(String, NbtTag)> {
    if let Some(removed) = key.strip_prefix(REMOVAL_MARKER) {
        let kind = component_type(removed)?;
        let NbtTag::Compound(_) = value else {
            return None;
        };
        return Some((
            format!("{REMOVAL_MARKER}{}", kind.location()),
            NbtTag::Compound(NbtCompound::new()),
        ));
    }
    let (kind, saved) = shaped(key, value, names, bytes)?;
    Some((kind.as_static_str().to_owned(), to_nbt_tag(&saved).ok()?))
}

fn component_type(key: &str) -> Option<DataComponentType> {
    let kind = DataComponentType::get(ResourceLocation::read(key).ok()?)?;
    kind.is_persistent().then_some(kind)
}

fn shaped<'a>(
    key: &str,
    value: &NbtTag,
    names: &'a InternedNames,
    bytes: &'a mut Vec<u8>,
) -> Option<(DataComponentType, Saved<'a, InternedNames>)> {
    let kind = component_type(key)?;
    let component = ComponentType(kind.id().number());
    let read = read_saved_bytes(component, value, names, bytes).ok()??;
    let saved = Saved::new(SHAPES, component, read, names)?;
    Some((kind, saved))
}

impl<'de> Deserialize<'de> for SavedItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(deserializer)?;
        if value.as_ref().as_str().is_some() {
            let id = value.read::<ResourceLocationBuf, D::Error>()?;
            return SavedItem::new(id, Count::ONE, NbtCompound::new()).map_err(D::Error::custom);
        }
        if value.as_ref().kind() != DataKind::Map {
            return Err(D::Error::custom("expected an item id or an item stack"));
        }
        value
            .read::<SavedItemRepr, D::Error>()?
            .item()
            .map_err(D::Error::custom)
    }
}
