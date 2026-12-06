use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum NoiseParam {}

pub const NOISE: RegistryKey<crate::registry_keys::NoiseParam> =
    <crate::registry_keys::NoiseParam as Registered>::REGISTRY;
impl Registered for crate::registry_keys::NoiseParam {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/noise"));
}
