use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const MOB_EFFECT: RegistryKey<crate::mob_effect_keys::MobEffect> =
    <crate::mob_effect_keys::MobEffect as Registered>::REGISTRY;
