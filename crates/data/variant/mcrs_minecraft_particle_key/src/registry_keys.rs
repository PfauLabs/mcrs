use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const PARTICLE_TYPE: RegistryKey<crate::particle_type_keys::ParticleType> =
    <crate::particle_type_keys::ParticleType as Registered>::REGISTRY;

pub const POSITION_SOURCE_TYPE: RegistryKey<crate::position_source_type_keys::PositionSourceType> =
    <crate::position_source_type_keys::PositionSourceType as Registered>::REGISTRY;
