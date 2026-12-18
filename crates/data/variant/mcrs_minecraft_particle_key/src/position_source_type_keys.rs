use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum PositionSourceType;
    Block = "minecraft:block",
    Entity = "minecraft:entity",
}

impl Registered for PositionSourceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:position_source_type"));
}
