use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum WorldPreset {}

pub const WORLD_PRESET: RegistryKey<crate::registry_keys::WorldPreset> =
    <crate::registry_keys::WorldPreset as Registered>::REGISTRY;
impl Registered for crate::registry_keys::WorldPreset {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/world_preset"));
}
