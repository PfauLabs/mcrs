use std::fmt;

use mcrs_minecraft_codec::{Bounded, cut_int_value, int_value, is_default};
use mcrs_minecraft_data_value::{DataKind, DataValue, DataValueRef};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_shape_codec::{ComponentPatchFile, Saved};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_registry_catalog::{Names, STATIC_REGISTRIES};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use serde::de::Error as _;
use serde::ser::SerializeMap;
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
            components: canonical(components),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SavedItemError {
    AirItem,
    CountOutOfRange,
}

impl fmt::Display for SavedItemError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AirItem => formatter.write_str("Item must not be minecraft:air"),
            Self::CountOutOfRange => formatter.write_str("Value must be within range [1;99]"),
        }
    }
}

impl core::error::Error for SavedItemError {}

#[derive(Deserialize)]
struct SavedItemRepr {
    id: ResourceLocationBuf,
    #[serde(default, deserialize_with = "stack_count")]
    count: Bounded<1, 99, 1>,
    #[serde(default, deserialize_with = "components")]
    components: NbtCompound,
}

fn components<'de, D: Deserializer<'de>>(d: D) -> Result<NbtCompound, D::Error> {
    if d.is_human_readable() {
        ComponentPatchFile::deserialize(d).map(ComponentPatchFile::into_compound)
    } else {
        NbtCompound::deserialize(d)
    }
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
        SavedItem::new(self.id, count, self.components)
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
        let names = ScratchNames::of_components(self.0);
        let mut bytes = Vec::new();
        let mut map = serializer.serialize_map(Some(self.0.child_tags.len()))?;
        for (key, value) in &self.0.child_tags {
            bytes.clear();
            match shaped(key, value, &names, &mut bytes) {
                Some((_, saved)) if to_nbt_tag(&saved).is_ok() => {
                    map.serialize_entry(key, &saved)?;
                }
                _ => map.serialize_entry(key, value)?,
            }
        }
        map.end()
    }
}

const REMOVAL_MARKER: char = '!';

fn canonical(components: NbtCompound) -> NbtCompound {
    let names = ScratchNames::of_components(&components);
    let mut bytes = Vec::new();
    let mut child_tags: Vec<(String, NbtTag)> = Vec::with_capacity(components.child_tags.len());
    for (key, value) in &components.child_tags {
        bytes.clear();
        let entry = canonical_entry(key, value, &names, &mut bytes)
            .unwrap_or_else(|| (key.clone(), value.clone()));
        if child_tags.iter().any(|(known, _)| *known == entry.0) {
            return components;
        }
        child_tags.push(entry);
    }
    NbtCompound { child_tags }
}

fn canonical_entry(
    key: &str,
    value: &NbtTag,
    names: &ScratchNames,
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
    names: &'a ScratchNames,
    bytes: &'a mut Vec<u8>,
) -> Option<(DataComponentType, Saved<'a, ScratchNames>)> {
    let kind = component_type(key)?;
    let component = ComponentType(kind.id().number());
    let read = read_saved_bytes(component, value, names, bytes).ok()??;
    let saved = Saved::new(SHAPES, component, read, names)?;
    Some((kind, saved))
}

#[derive(Default)]
pub struct ScratchNames {
    interned: Vec<ResourceLocationBuf>,
}

impl ScratchNames {
    #[must_use]
    pub fn of<'a>(saved: impl IntoIterator<Item = DataValueRef<'a>>) -> Self {
        let mut interned = Vec::new();
        for value in saved {
            collect(value, &mut interned);
        }
        interned.sort();
        interned.dedup();
        Self { interned }
    }

    fn of_components(components: &NbtCompound) -> Self {
        let mut interned = Vec::new();
        for (key, value) in &components.child_tags {
            interned.extend(ResourceLocationBuf::read(key));
            collect(value.into(), &mut interned);
        }
        interned.sort();
        interned.dedup();
        Self { interned }
    }

    fn interned_id(&self, name: ResourceLocation<'_>) -> Option<u16> {
        let index = self
            .interned
            .binary_search_by(|candidate| candidate.as_location().cmp(&name))
            .ok()?;
        u16::try_from(index).ok()
    }

    fn interned_name(&self, id: u16) -> Option<ResourceLocation<'_>> {
        self.interned
            .get(usize::from(id))
            .map(ResourceLocationBuf::as_location)
    }
}

fn collect(value: DataValueRef<'_>, names: &mut Vec<ResourceLocationBuf>) {
    if let Some(text) = value.as_str() {
        let text = text.strip_prefix('#').unwrap_or(text);
        names.extend(ResourceLocationBuf::read(text));
    }
    for item in value.items().into_iter().flatten() {
        collect(item, names);
    }
    for (key, value) in value.entries().into_iter().flatten() {
        names.extend(ResourceLocationBuf::read(key));
        collect(value, names);
    }
}

fn listed(table: NameTable) -> Option<&'static [ResourceLocation<'static>]> {
    STATIC_REGISTRIES
        .iter()
        .find_map(|&(key, names)| match names {
            Names::Listed(listed) if key == table.registry() => Some(listed),
            Names::Listed(_) | Names::Reported => None,
        })
}

impl NameLookup for ScratchNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        match listed(table) {
            Some(names) => u16::try_from(names.iter().position(|known| *known == name)?).ok(),
            None => self.interned_id(name),
        }
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        match listed(table) {
            Some(names) => names.get(usize::from(id)).copied(),
            None => self.interned_name(id),
        }
    }

    fn tag_id(&self, _table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.interned_id(name)
    }

    fn tag_name(&self, _table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.interned_name(id)
    }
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
