use crate::component::registry_ref::registry_key_component;
use mcrs_minecraft_decorated_pot_pattern::DecoratedPotPattern;
use mcrs_minecraft_entity::villager_type_keys::VillagerType;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};

registry_key_component! {
    VillagerVariant(VillagerType),
    WolfVariant(mcrs_minecraft_entity::variant::WolfVariant),
    WolfSoundVariant(mcrs_minecraft_entity::variant::WolfSoundVariant),
    PigVariant(mcrs_minecraft_entity::variant::PigVariant),
    PigSoundVariant(mcrs_minecraft_entity::variant::PigSoundVariant),
    CowVariant(mcrs_minecraft_entity::variant::CowVariant),
    CowSoundVariant(mcrs_minecraft_entity::variant::CowSoundVariant),
    ChickenVariant(mcrs_minecraft_entity::variant::ChickenVariant),
    ChickenSoundVariant(mcrs_minecraft_entity::variant::ChickenSoundVariant),
    ZombieNautilusVariant(mcrs_minecraft_entity::variant::ZombieNautilusVariant),
    FrogVariant(mcrs_minecraft_entity::variant::FrogVariant),
    CatVariant(mcrs_minecraft_entity::variant::CatVariant),
    CatSoundVariant(mcrs_minecraft_entity::variant::CatSoundVariant),
    ProvidesPotteryPattern(DecoratedPotPattern),
}
