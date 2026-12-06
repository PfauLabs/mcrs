use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const MOB_EFFECT: RegistryKey<crate::mob_effect_keys::MobEffect> =
    <crate::mob_effect_keys::MobEffect as Registered>::REGISTRY;
impl Registered for crate::mob_effect_keys::MobEffect {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:mob_effect"));
}
