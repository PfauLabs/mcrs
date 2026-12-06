use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const NOISE_SETTINGS: RegistryKey<crate::NoiseSettings> =
    <crate::NoiseSettings as Registered>::REGISTRY;
impl Registered for crate::NoiseSettings {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/noise_settings"));
}
