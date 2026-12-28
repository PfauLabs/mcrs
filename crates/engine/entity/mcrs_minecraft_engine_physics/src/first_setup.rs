use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_engine_entity_data::LeftHanded;
use mcrs_minecraft_entity_attribute::InstanceModifier;
use mcrs_minecraft_entity_attribute::ModifierKind;
use mcrs_minecraft_entity_data_key::chicken_sound_variant_keys;
use mcrs_minecraft_entity_data_key::cow_sound_variant_keys;
use mcrs_minecraft_entity_data_key::pig_sound_variant_keys;
use mcrs_minecraft_entity_data_key::registry_keys::CHICKEN_SOUND_VARIANT;
use mcrs_minecraft_entity_data_key::registry_keys::COW_SOUND_VARIANT;
use mcrs_minecraft_entity_data_key::registry_keys::PIG_SOUND_VARIANT;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_kind::VariantIndices;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity::MetadataEntry;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_resource_id::Id;

const LEFT_HANDED: f64 = 0.05;
const FOLLOW_RANGE_SPREAD: f64 = 0.11485;

#[derive(Default)]
pub(crate) struct FirstSetup {
    pub(crate) left_handed: Option<LeftHanded>,
    pub(crate) follow_range: Option<InstanceModifier>,
    pub(crate) looks: MobLooks,
}

pub(crate) fn first_setup(
    entity_type: EntityType,
    stream: &KeyedStream,
    registries: Option<&Registries>,
) -> FirstSetup {
    if entity_type == EntityType::CaveSpider {
        return FirstSetup::default();
    }
    let unit = stream.unit(0);
    let sound = match entity_type {
        EntityType::Pig => pick(
            registries,
            PIG_SOUND_VARIANT.location(),
            pig_sound_variant_keys::CLASSIC.location(),
            unit,
        )
        .map(MetaDataValue::PigSoundVariant),
        EntityType::Cow => pick(
            registries,
            COW_SOUND_VARIANT.location(),
            cow_sound_variant_keys::CLASSIC.location(),
            unit,
        )
        .map(MetaDataValue::CowSoundVariant),
        EntityType::Chicken => pick(
            registries,
            CHICKEN_SOUND_VARIANT.location(),
            chicken_sound_variant_keys::CLASSIC.location(),
            unit,
        )
        .map(MetaDataValue::ChickenSoundVariant),
        _ => None,
    };
    let type_entries = VariantIndices::of(entity_type)
        .sound_variant
        .zip(sound)
        .map(|(index, value)| MetadataEntry { index, value })
        .into_iter()
        .collect();
    FirstSetup {
        left_handed: (stream.unit(1) < LEFT_HANDED).then_some(LeftHanded(true)),
        follow_range: Some(InstanceModifier::new(
            rl!("minecraft:random_spawn_bonus").to_buf(),
            FOLLOW_RANGE_SPREAD * (stream.unit(2) - stream.unit(3)),
            ModifierOperation::AddMultipliedBase,
            ModifierKind::Permanent,
        )),
        looks: MobLooks { type_entries },
    }
}

fn pick<R>(
    registries: Option<&Registries>,
    registry: ResourceLocation<'static>,
    default: ResourceLocation<'static>,
    unit: f64,
) -> Option<Id<R>> {
    let names = registries?.names_of(registry)?;
    let index = ((unit * names.len() as f64) as usize).min(names.len().saturating_sub(1));
    let name = names.get(index)?;
    if *name == default {
        return None;
    }
    Id::checked(u16::try_from(index).ok()?, names.len())
}
