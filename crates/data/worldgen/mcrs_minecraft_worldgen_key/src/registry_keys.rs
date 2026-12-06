use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum Biome {}

pub const BIOME: RegistryKey<crate::registry_keys::Biome> =
    <crate::registry_keys::Biome as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Biome {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/biome"));
}

pub const BIOME_SOURCE: RegistryKey<crate::biome_source_keys::BiomeSourceType> =
    <crate::biome_source_keys::BiomeSourceType as Registered>::REGISTRY;
impl Registered for crate::biome_source_keys::BiomeSourceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/biome_source"));
}

pub enum ConfiguredCarver {}

pub const CARVER: RegistryKey<crate::registry_keys::ConfiguredCarver> =
    <crate::registry_keys::ConfiguredCarver as Registered>::REGISTRY;
impl Registered for crate::registry_keys::ConfiguredCarver {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/carver"));
}

pub enum MultiNoiseBiomeSourceParameterList {}

pub const MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST: RegistryKey<
    crate::registry_keys::MultiNoiseBiomeSourceParameterList,
> = <crate::registry_keys::MultiNoiseBiomeSourceParameterList as Registered>::REGISTRY;
impl Registered for crate::registry_keys::MultiNoiseBiomeSourceParameterList {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(
        "minecraft:worldgen/multi_noise_biome_source_parameter_list"
    ));
}

pub enum NoiseSettings {}

pub const NOISE_SETTINGS: RegistryKey<crate::registry_keys::NoiseSettings> =
    <crate::registry_keys::NoiseSettings as Registered>::REGISTRY;
impl Registered for crate::registry_keys::NoiseSettings {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/noise_settings"));
}

pub enum PlacedFeature {}

pub const PLACED_FEATURE: RegistryKey<crate::registry_keys::PlacedFeature> =
    <crate::registry_keys::PlacedFeature as Registered>::REGISTRY;
impl Registered for crate::registry_keys::PlacedFeature {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/placed_feature"));
}

pub enum Structure {}

pub const STRUCTURE: RegistryKey<crate::registry_keys::Structure> =
    <crate::registry_keys::Structure as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Structure {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/structure"));
}
