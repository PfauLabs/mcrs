use crate::component::registry_ref::registry_key_component;
use mcrs_minecraft_decorated_pot_pattern_key::registry_keys::DecoratedPotPattern;
use mcrs_minecraft_entity_data_key::villager_type_keys::VillagerType;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};

registry_key_component! {
    VillagerVariant(VillagerType),
    WolfVariant(mcrs_minecraft_entity_data_key::registry_keys::WolfVariant),
    WolfSoundVariant(mcrs_minecraft_entity_data_key::registry_keys::WolfSoundVariant),
    PigVariant(mcrs_minecraft_entity_data_key::registry_keys::PigVariant),
    PigSoundVariant(mcrs_minecraft_entity_data_key::registry_keys::PigSoundVariant),
    CowVariant(mcrs_minecraft_entity_data_key::registry_keys::CowVariant),
    CowSoundVariant(mcrs_minecraft_entity_data_key::registry_keys::CowSoundVariant),
    ChickenVariant(mcrs_minecraft_entity_data_key::registry_keys::ChickenVariant),
    ChickenSoundVariant(mcrs_minecraft_entity_data_key::registry_keys::ChickenSoundVariant),
    ZombieNautilusVariant(mcrs_minecraft_entity_data_key::registry_keys::ZombieNautilusVariant),
    FrogVariant(mcrs_minecraft_entity_data_key::registry_keys::FrogVariant),
    CatVariant(mcrs_minecraft_entity_data_key::registry_keys::CatVariant),
    CatSoundVariant(mcrs_minecraft_entity_data_key::registry_keys::CatSoundVariant),
    ProvidesPotteryPattern(DecoratedPotPattern),
}
