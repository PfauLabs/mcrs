use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_attribute::InstanceEdit;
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
use mcrs_minecraft_entity_kind::is_mob;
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
const RANDOM_SPAWN_BONUS: ResourceLocation<'static> = rl!("minecraft:random_spawn_bonus");

#[derive(Debug, Default, PartialEq)]
pub struct FirstSetup {
    pub looks: MobLooks,
    pub attributes: Option<Attributes>,
}

#[must_use]
pub fn first_setup(
    entity_type: EntityType,
    stream: &KeyedStream,
    registries: Option<&Registries>,
) -> FirstSetup {
    if !is_mob(entity_type) || entity_type == EntityType::CaveSpider {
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
    let looks = MobLooks {
        no_ai: false,
        left_handed: stream.unit(1) < LEFT_HANDED,
        type_entries,
    };
    let attributes = attribute_bases(entity_type)
        .and_then(|bases| spawn_bonus(bases, stream))
        .map(Attributes::new);
    FirstSetup { looks, attributes }
}

fn spawn_bonus(bases: AttributeBases, stream: &KeyedStream) -> Option<AttributeInstances> {
    let modifier = InstanceModifier::new(
        RANDOM_SPAWN_BONUS.to_buf(),
        FOLLOW_RANGE_SPREAD * (stream.unit(2) - stream.unit(3)),
        ModifierOperation::AddMultipliedBase,
        ModifierKind::Permanent,
    );
    let mut instances = AttributeInstances::new(bases);
    instances
        .apply(Attribute::FollowRange, &InstanceEdit::Put(modifier))
        .ok()
        .map(|_| instances)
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
