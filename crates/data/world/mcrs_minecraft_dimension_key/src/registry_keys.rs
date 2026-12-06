use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum Dimension {}

pub const DIMENSION: RegistryKey<crate::registry_keys::Dimension> =
    <crate::registry_keys::Dimension as Registered>::REGISTRY;
impl Registered for crate::registry_keys::Dimension {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dimension"));
}

pub enum DimensionType {}

pub const DIMENSION_TYPE: RegistryKey<crate::registry_keys::DimensionType> =
    <crate::registry_keys::DimensionType as Registered>::REGISTRY;
impl Registered for crate::registry_keys::DimensionType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dimension_type"));
}

pub const CHUNK_GENERATOR: RegistryKey<crate::chunk_generator_keys::ChunkGeneratorType> =
    <crate::chunk_generator_keys::ChunkGeneratorType as Registered>::REGISTRY;
impl Registered for crate::chunk_generator_keys::ChunkGeneratorType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/chunk_generator"));
}
