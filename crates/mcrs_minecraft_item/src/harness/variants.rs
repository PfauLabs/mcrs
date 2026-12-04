use super::registry_ref::registry_key_component_samples;
use super::{Sample, entry};
use crate::component::{
    CatSoundVariant, CatVariant, ChickenSoundVariant, ChickenVariant, CowSoundVariant, CowVariant,
    FrogVariant, PigSoundVariant, PigVariant, ProvidesPotteryPattern, VillagerVariant,
    WolfSoundVariant, WolfVariant, ZombieNautilusVariant,
};

registry_key_component_samples! {
    VillagerVariant ["plains", "desert"],
    WolfVariant ["pale", "ashen"],
    WolfSoundVariant ["classic", "big"],
    PigVariant ["temperate", "cold"],
    PigSoundVariant ["classic", "mini"],
    CowVariant ["temperate", "warm"],
    CowSoundVariant ["classic", "moody"],
    ChickenVariant ["temperate", "cold"],
    ChickenSoundVariant ["classic", "picky"],
    ZombieNautilusVariant ["temperate", "warm"],
    FrogVariant ["temperate", "warm"],
    CatVariant ["tabby", "jellie"],
    CatSoundVariant ["classic", "royal"],
    ProvidesPotteryPattern ["angler", "skull"],
}
