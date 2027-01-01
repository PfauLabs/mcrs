use std::borrow::Cow;
use std::fmt;

use mcrs_minecraft_codec::{Bounded, cut_bounded, is_default};
use mcrs_minecraft_data_value::{DataKind, DataValue};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::{ComponentPatchFile, InternedNames, Saved};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::CompoundRef;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::Error as _;
use serde::ser::{Error as _, SerializeMap};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub struct SavedItem {
    id: ResourceLocationBuf,
    count: Count,
    components: Compound,
}

impl SavedItem {
    pub fn new(
        id: ResourceLocationBuf,
        count: Count,
        components: Compound,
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
    pub fn components(&self) -> &Compound {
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

pub fn saved_count<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i32, D::Error> {
    cut_bounded::<D, 1, 99, 1>(deserializer).map(i32::from)
}

fn default_count() -> i32 {
    1
}

#[derive(Deserialize)]
struct SavedItemRepr {
    id: ResourceLocationBuf,
    #[serde(default = "default_count", deserialize_with = "saved_count")]
    count: i32,
    #[serde(default)]
    components: ComponentPatchFile,
}

impl SavedItemRepr {
    fn item(self) -> Result<SavedItem, SavedItemError> {
        let count = u8::try_from(self.count)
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
            components: ShapedComponents(self.components.view()),
        }
        .serialize(serializer)
    }
}

struct ShapedComponents<'a>(CompoundRef<'a>);

impl ShapedComponents<'_> {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for ShapedComponents<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let names = interned_names(self.0);
        let mut bytes = Vec::new();
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in self.0.iter() {
            let key = key.as_str();
            if key.starts_with(REMOVAL_MARKER) {
                map.serialize_entry(&key, &Compound::new())?;
                continue;
            }
            bytes.clear();
            let (_, saved) = shaped(&key, value, &names, &mut bytes)
                .ok_or_else(|| S::Error::custom(SavedItemError::Component(key.to_string())))?;
            map.serialize_entry(&key, &saved)?;
        }
        map.end()
    }
}

const REMOVAL_MARKER: char = '!';

fn interned_names(components: CompoundRef<'_>) -> InternedNames<'_> {
    InternedNames::of(
        components.iter().map(|(key, _)| key.as_str()),
        components.iter().map(|(_, value)| value.into()),
    )
}

fn canonical(components: Compound) -> Result<Compound, SavedItemError> {
    let names = interned_names(components.view());
    let mut bytes = Vec::new();
    let mut canonical_form = Compound::new();
    for (key, value) in components.iter() {
        let key = key.as_str();
        bytes.clear();
        let (key, value) = canonical_entry(&key, value, &names, &mut bytes)
            .filter(|(canonical, _)| !canonical_form.contains_key(canonical))
            .ok_or_else(|| SavedItemError::Component(key.to_string()))?;
        canonical_form.insert(key, value);
    }
    Ok(canonical_form)
}

#[must_use]
pub fn canonical_component(key: &str, value: TagRef<'_>) -> Option<(String, Tag)> {
    let names = InternedNames::of([Cow::Borrowed(key)], [value.into()]);
    canonical_entry(key, value, &names, &mut Vec::new())
}

#[must_use]
pub fn reads_component(key: &str, value: TagRef<'_>, bytes: &mut Vec<u8>) -> bool {
    if let Some(removed) = key.strip_prefix(REMOVAL_MARKER) {
        return component_type(removed).is_some() && matches!(value, TagRef::Compound(_));
    }
    let Some(kind) = component_type(key) else {
        return false;
    };
    let names = InternedNames::of([], [value.into()]);
    bytes.clear();
    read_saved_bytes(ComponentType(kind.id().number()), value, &names, bytes)
        .is_ok_and(|read| read.is_some())
}

fn canonical_entry(
    key: &str,
    value: TagRef<'_>,
    names: &InternedNames<'_>,
    bytes: &mut Vec<u8>,
) -> Option<(String, Tag)> {
    if let Some(removed) = key.strip_prefix(REMOVAL_MARKER) {
        let kind = component_type(removed)?;
        let TagRef::Compound(_) = value else {
            return None;
        };
        return Some((
            format!("{REMOVAL_MARKER}{}", kind.location()),
            Tag::Compound(Compound::new()),
        ));
    }
    let (kind, saved) = shaped(key, value, names, bytes)?;
    Some((kind.as_static_str().to_owned(), to_nbt_tag(&saved).ok()?))
}

fn component_type(key: &str) -> Option<DataComponentType> {
    let kind = DataComponentType::read(key)?;
    kind.is_persistent().then_some(kind)
}

fn shaped<'a>(
    key: &str,
    value: TagRef<'_>,
    names: &'a InternedNames<'a>,
    bytes: &'a mut Vec<u8>,
) -> Option<(DataComponentType, Saved<'a, InternedNames<'a>>)> {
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
            return SavedItem::new(id, Count::ONE, Compound::new()).map_err(D::Error::custom);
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
