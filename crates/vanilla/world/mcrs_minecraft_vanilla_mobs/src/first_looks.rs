use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_engine_entity_data::LeftHanded;
use mcrs_minecraft_entity::is_ageable;
use mcrs_minecraft_entity_data_key::chicken_sound_variant_keys;
use mcrs_minecraft_entity_data_key::cow_sound_variant_keys;
use mcrs_minecraft_entity_data_key::pig_sound_variant_keys;
use mcrs_minecraft_entity_data_key::registry_keys::CHICKEN_SOUND_VARIANT;
use mcrs_minecraft_entity_data_key::registry_keys::COW_SOUND_VARIANT;
use mcrs_minecraft_entity_data_key::registry_keys::PIG_SOUND_VARIANT;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_entity_kind::VariantIndices;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity::MetadataEntry;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;

const LEFT_HANDED: f64 = 0.05;

pub fn insert_first_looks(
    mut mob: EntityCommands,
    entity_type: EntityType,
    uuid: &EntityUuid,
    tick: u64,
    registries: Option<&Registries>,
) {
    if !is_ageable(entity_type) {
        return;
    }
    let stream = KeyedStream::new(uuid, tick);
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
    if let Some((index, value)) = VariantIndices::of(entity_type).sound_variant.zip(sound) {
        mob.insert(MobLooks {
            type_entries: vec![MetadataEntry { index, value }],
        });
    }
    if stream.unit(1) < LEFT_HANDED {
        mob.insert(LeftHanded(true));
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
