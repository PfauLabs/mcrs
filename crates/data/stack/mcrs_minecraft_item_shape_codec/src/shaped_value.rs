use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_data_value::{DataValue, DataValueRef, ReadError};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::{
    BLOCK_PREDICATE_ROOT, ENTITY_COMPONENTS_ROOT, ENTITY_PREDICATES_ROOT, ITEM_PREDICATE_ROOT,
    MOB_EFFECTS_PREDICATE_ROOT, SHAPES,
};
use mcrs_minecraft_item_shape::{NameLookup, NameTable, RootId, TextTape};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use serde::de::{self, DeserializeSeed};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::saved::Saved;
use crate::saved_seed::SavedSeed;

pub fn read_shaped<'de, D: Deserializer<'de>>(
    root: RootId,
    names: &impl NameLookup,
    deserializer: D,
) -> Result<Vec<u8>, D::Error> {
    let mut bytes = Vec::new();
    SavedSeed::at_root(SHAPES, root, names, &mut bytes)
        .ok_or_else(|| de::Error::custom("the shape file has no such root"))?
        .deserialize(deserializer)?;
    Ok(bytes)
}

macro_rules! shaped_files {
    ($($file:ident = $root:ident;)*) => {$(
        #[derive(Debug, Clone, PartialEq)]
        pub struct $file(Canonical);

        impl $file {
            #[must_use]
            pub fn as_ref(&self) -> DataValueRef<'_> {
                self.0.value.as_ref()
            }
        }

        impl Serialize for $file {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                TextTape::binary(&self.0.tape).serialize(serializer)
            }
        }

        impl<'de> Deserialize<'de> for $file {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let file = DataValue::deserialize(deserializer)?;
                Canonical::read($root, file.as_ref())
                    .map(Self)
                    .map_err(de::Error::custom)
            }
        }
    )*};
}

shaped_files! {
    BlockPredicateFile = BLOCK_PREDICATE_ROOT;
    ItemPredicateFile = ITEM_PREDICATE_ROOT;
    EntityComponentsFile = ENTITY_COMPONENTS_ROOT;
    EntityPredicatesFile = ENTITY_PREDICATES_ROOT;
    MobEffectsFile = MOB_EFFECTS_PREDICATE_ROOT;
}

#[derive(Debug, Clone, PartialEq)]
struct Canonical {
    tape: Vec<u8>,
    value: DataValue,
}

impl Canonical {
    fn read(root: RootId, file: DataValueRef<'_>) -> Result<Self, de::value::Error> {
        let names = InternedNames::of(file);
        let bytes = read_shaped(root, &names, file.into_deserializer())
            .map_err(<de::value::Error as de::Error>::custom)?;
        let saved = Saved::at_root(SHAPES, root, &bytes, &names).ok_or_else(|| {
            <de::value::Error as de::Error>::custom("the value has no saved form")
        })?;
        let mut tape = Vec::new();
        TextTape::record(&saved, &mut tape)
            .map_err(|error| <de::value::Error as de::Error>::custom(error.to_string()))?;
        let value = DataValue::deserialize(TextTape::binary(&tape))?;
        Ok(Self { tape, value })
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ComponentPatchFile(NbtCompound);

impl ComponentPatchFile {
    #[must_use]
    pub fn compound(&self) -> &NbtCompound {
        &self.0
    }

    #[must_use]
    pub fn into_compound(self) -> NbtCompound {
        self.0
    }
}

impl<'de> Deserialize<'de> for ComponentPatchFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = deserializer.is_human_readable();
        let file = DataValue::deserialize(deserializer)?;
        if json {
            check_values(file.as_ref()).map_err(de::Error::custom)?;
        }
        file.read().map(Self)
    }
}

fn check_values(patch: DataValueRef<'_>) -> Result<(), ReadError> {
    let names = InternedNames::of(patch);
    let mut bytes = Vec::new();
    for (name, value) in patch.entries().into_iter().flatten() {
        let Some(kind) = DataComponentType::read(name) else {
            continue;
        };
        let component = ComponentType(kind.id().number());
        bytes.clear();
        if let Some(seed) = SavedSeed::new(SHAPES, component, &names, &mut bytes) {
            seed.deserialize(value.into_deserializer())?;
        }
    }
    Ok(())
}

struct InternedNames(Vec<ResourceLocationBuf>);

impl InternedNames {
    fn of(value: DataValueRef<'_>) -> Self {
        let mut names = Vec::new();
        collect(value, &mut names);
        names.sort();
        names.dedup();
        Self(names)
    }
}

fn collect(value: DataValueRef<'_>, names: &mut Vec<ResourceLocationBuf>) {
    if let Some(text) = value.as_str() {
        collect_name(text, names);
    }
    for item in value.items().into_iter().flatten() {
        collect(item, names);
    }
    for (key, value) in value.entries().into_iter().flatten() {
        collect_name(key, names);
        collect(value, names);
    }
}

fn collect_name(text: &str, names: &mut Vec<ResourceLocationBuf>) {
    let text = text.strip_prefix('#').unwrap_or(text);
    names.extend(ResourceLocationBuf::read(text));
}

impl NameLookup for InternedNames {
    fn id(&self, _table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        let index = self
            .0
            .binary_search_by(|candidate| candidate.as_location().cmp(&name))
            .ok()?;
        u16::try_from(index).ok()
    }

    fn name(&self, _table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.0
            .get(usize::from(id))
            .map(ResourceLocationBuf::as_location)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.id(table, name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.name(table, id)
    }
}
