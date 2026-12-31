use mcrs_minecraft_entity::is_ageable;
use mcrs_minecraft_entity_kind::VariantIndices;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item::DyeColor;
use mcrs_minecraft_nbt::Number;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry, MobLooks};
use mcrs_minecraft_protocol_field::entity_data_index::{
    AGE_LOCKED, SHEEP_WOOL, SHEEP_WOOL_SHEARED,
};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{Registered, ResourceLocation, rl};
use mcrs_minecraft_resource_id::Id;

const DEFAULT_VARIANT: ResourceLocation = rl!("minecraft:temperate");
const DEFAULT_SOUND_VARIANT: ResourceLocation = rl!("minecraft:classic");

#[derive(Default)]
pub(crate) struct LookKeys {
    age_locked: bool,
    variant: Option<MetadataEntry<'static>>,
    sound_variant: Option<MetadataEntry<'static>>,
    color: Option<DyeColor>,
    sheared: bool,
}

impl LookKeys {
    pub(crate) fn read(
        &mut self,
        key: &str,
        tag: &NbtTag,
        entity_type: EntityType,
        registries: Option<&Registries>,
    ) -> Option<()> {
        match (key, entity_type) {
            ("AgeLocked", _) if is_ageable(entity_type) && entity_type != EntityType::Frog => {
                self.age_locked = boolean(tag);
            }
            ("variant", _) => {
                let index = VariantIndices::of(entity_type).variant?;
                self.variant = variant(entity_type, tag, registries)
                    .map(|value| MetadataEntry { index, value });
            }
            ("sound_variant", _) => {
                let index = VariantIndices::of(entity_type).sound_variant?;
                self.sound_variant = sound_variant(entity_type, tag, registries)
                    .map(|value| MetadataEntry { index, value });
            }
            ("Color", EntityType::Sheep) => self.color = color(tag),
            ("Sheared", EntityType::Sheep) => self.sheared = boolean(tag),
            _ => return None,
        }
        Some(())
    }
}

impl From<LookKeys> for MobLooks {
    fn from(keys: LookKeys) -> Self {
        let color = keys.color.unwrap_or(DyeColor::White) as i8;
        let wool = color | if keys.sheared { SHEEP_WOOL_SHEARED } else { 0 };
        let age_locked = keys.age_locked.then_some(MetadataEntry {
            index: AGE_LOCKED,
            value: MetaDataValue::Boolean(true),
        });
        let wool = (wool != 0).then_some(MetadataEntry {
            index: SHEEP_WOOL,
            value: MetaDataValue::Byte(wool),
        });
        Self {
            type_entries: [age_locked, wool, keys.variant, keys.sound_variant]
                .into_iter()
                .flatten()
                .collect(),
        }
    }
}

pub(crate) fn boolean(tag: &NbtTag) -> bool {
    tag.as_number().is_some_and(Number::floor_to_bool)
}

fn color(tag: &NbtTag) -> Option<DyeColor> {
    let id = usize::try_from(tag.as_number()?.floor_to_i8()).ok()?;
    DyeColor::ALL.get(id).copied()
}

fn variant(
    entity_type: EntityType,
    tag: &NbtTag,
    registries: Option<&Registries>,
) -> Option<MetaDataValue<'static>> {
    Some(match entity_type {
        EntityType::Pig => MetaDataValue::PigVariant(named(tag, registries, DEFAULT_VARIANT)?),
        EntityType::Cow => MetaDataValue::CowVariant(named(tag, registries, DEFAULT_VARIANT)?),
        EntityType::Chicken => {
            MetaDataValue::ChickenVariant(named(tag, registries, DEFAULT_VARIANT)?)
        }
        _ => return None,
    })
}

fn sound_variant(
    entity_type: EntityType,
    tag: &NbtTag,
    registries: Option<&Registries>,
) -> Option<MetaDataValue<'static>> {
    let default = DEFAULT_SOUND_VARIANT;
    Some(match entity_type {
        EntityType::Pig => MetaDataValue::PigSoundVariant(named(tag, registries, default)?),
        EntityType::Cow => MetaDataValue::CowSoundVariant(named(tag, registries, default)?),
        EntityType::Chicken => MetaDataValue::ChickenSoundVariant(named(tag, registries, default)?),
        _ => return None,
    })
}

fn named<R: Registered>(
    tag: &NbtTag,
    registries: Option<&Registries>,
    default: ResourceLocation<'_>,
) -> Option<Id<R>> {
    let NbtTag::String(name) = tag else {
        return None;
    };
    let name = ResourceLocation::parse(name).filter(|name| *name != default)?;
    registries?.entries::<R>()?.by_name(name)
}
