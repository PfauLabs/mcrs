use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::{
    BOOK_TITLE_ROOT, SHAPES, WRITABLE_BOOK_PAGE_ROOT, WRITTEN_BOOK_PAGE_ROOT,
};
use mcrs_minecraft_item_shape::{NoNames, RootId};
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use serde::de::{self, DeserializeSeed};
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone)]
pub struct BookTitleFile(pub Vec<u8>);

#[derive(Debug, Clone)]
pub struct WritablePageFile(pub Vec<u8>);

#[derive(Debug, Clone)]
pub struct WrittenPageFile(pub Vec<u8>);

#[derive(Debug, Clone)]
pub struct ExplosionFile(pub Vec<u8>);

#[derive(Debug, Clone)]
pub struct CustomDataFile(pub Vec<u8>);

impl<'de> Deserialize<'de> for BookTitleFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        shaped(BOOK_TITLE_ROOT, deserializer).map(Self)
    }
}

impl<'de> Deserialize<'de> for WritablePageFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        shaped(WRITABLE_BOOK_PAGE_ROOT, deserializer).map(Self)
    }
}

impl<'de> Deserialize<'de> for WrittenPageFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        shaped(WRITTEN_BOOK_PAGE_ROOT, deserializer).map(Self)
    }
}

impl<'de> Deserialize<'de> for ExplosionFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        shaped(
            component(DataComponentType::FireworkExplosion),
            deserializer,
        )
        .map(Self)
    }
}

impl<'de> Deserialize<'de> for CustomDataFile {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        shaped(component(DataComponentType::CustomData), deserializer).map(Self)
    }
}

fn component(component: DataComponentType) -> RootId {
    RootId::Component(ComponentType(component.id().number()))
}

fn shaped<'de, D: Deserializer<'de>>(root: RootId, deserializer: D) -> Result<Vec<u8>, D::Error> {
    let tag = <NbtTag as Deserialize>::deserialize(deserializer)?;
    let mut bytes = Vec::new();
    SavedSeed::at_root(SHAPES, root, &NoNames, &mut bytes)
        .ok_or_else(|| de::Error::custom("the shape file has no such root"))?
        .deserialize(TagDeserializer(&tag))
        .map_err(de::Error::custom)?;
    Ok(bytes)
}
