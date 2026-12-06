use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum CatSoundVariant {}

pub const CAT_SOUND_VARIANT: RegistryKey<crate::registry_keys::CatSoundVariant> =
    <crate::registry_keys::CatSoundVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::CatSoundVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:cat_sound_variant"));
}

pub enum CatVariant {}

pub const CAT_VARIANT: RegistryKey<crate::registry_keys::CatVariant> =
    <crate::registry_keys::CatVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::CatVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:cat_variant"));
}

pub enum ChickenSoundVariant {}

pub const CHICKEN_SOUND_VARIANT: RegistryKey<crate::registry_keys::ChickenSoundVariant> =
    <crate::registry_keys::ChickenSoundVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ChickenSoundVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:chicken_sound_variant"));
}

pub enum ChickenVariant {}

pub const CHICKEN_VARIANT: RegistryKey<crate::registry_keys::ChickenVariant> =
    <crate::registry_keys::ChickenVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ChickenVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:chicken_variant"));
}

pub enum CowSoundVariant {}

pub const COW_SOUND_VARIANT: RegistryKey<crate::registry_keys::CowSoundVariant> =
    <crate::registry_keys::CowSoundVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::CowSoundVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:cow_sound_variant"));
}

pub enum CowVariant {}

pub const COW_VARIANT: RegistryKey<crate::registry_keys::CowVariant> =
    <crate::registry_keys::CowVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::CowVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:cow_variant"));
}

pub enum DamageType {}

pub const DAMAGE_TYPE: RegistryKey<crate::registry_keys::DamageType> =
    <crate::registry_keys::DamageType as Registered>::REGISTRY;
impl Registered for crate::registry_keys::DamageType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:damage_type"));
}

pub enum FrogVariant {}

pub const FROG_VARIANT: RegistryKey<crate::registry_keys::FrogVariant> =
    <crate::registry_keys::FrogVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::FrogVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:frog_variant"));
}

pub enum PigSoundVariant {}

pub const PIG_SOUND_VARIANT: RegistryKey<crate::registry_keys::PigSoundVariant> =
    <crate::registry_keys::PigSoundVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::PigSoundVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:pig_sound_variant"));
}

pub enum PigVariant {}

pub const PIG_VARIANT: RegistryKey<crate::registry_keys::PigVariant> =
    <crate::registry_keys::PigVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::PigVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:pig_variant"));
}

pub const SPAWN_CONDITION_TYPE: RegistryKey<crate::spawn_condition_type_keys::SpawnConditionType> =
    <crate::spawn_condition_type_keys::SpawnConditionType as Registered>::REGISTRY;
impl Registered for crate::spawn_condition_type_keys::SpawnConditionType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:spawn_condition_type"));
}

pub const VILLAGER_PROFESSION: RegistryKey<crate::villager_profession_keys::VillagerProfession> =
    <crate::villager_profession_keys::VillagerProfession as Registered>::REGISTRY;
impl Registered for crate::villager_profession_keys::VillagerProfession {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:villager_profession"));
}

pub const VILLAGER_TYPE: RegistryKey<crate::villager_type_keys::VillagerType> =
    <crate::villager_type_keys::VillagerType as Registered>::REGISTRY;
impl Registered for crate::villager_type_keys::VillagerType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:villager_type"));
}

pub enum WolfSoundVariant {}

pub const WOLF_SOUND_VARIANT: RegistryKey<crate::registry_keys::WolfSoundVariant> =
    <crate::registry_keys::WolfSoundVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::WolfSoundVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:wolf_sound_variant"));
}

pub enum WolfVariant {}

pub const WOLF_VARIANT: RegistryKey<crate::registry_keys::WolfVariant> =
    <crate::registry_keys::WolfVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::WolfVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:wolf_variant"));
}

pub enum ZombieNautilusVariant {}

pub const ZOMBIE_NAUTILUS_VARIANT: RegistryKey<crate::registry_keys::ZombieNautilusVariant> =
    <crate::registry_keys::ZombieNautilusVariant as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ZombieNautilusVariant {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:zombie_nautilus_variant"));
}
