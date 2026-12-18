use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const ENTITY_TYPE: RegistryKey<crate::entity_type_keys::EntityType> =
    <crate::entity_type_keys::EntityType as Registered>::REGISTRY;
