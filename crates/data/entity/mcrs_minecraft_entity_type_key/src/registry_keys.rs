use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub const ENTITY_TYPE: RegistryKey<crate::entity_type_keys::EntityType> =
    <crate::entity_type_keys::EntityType as Registered>::REGISTRY;
impl Registered for crate::entity_type_keys::EntityType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:entity_type"));
}
