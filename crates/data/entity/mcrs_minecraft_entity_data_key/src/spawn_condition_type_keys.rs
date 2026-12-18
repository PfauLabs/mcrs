use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum SpawnConditionType;
    Structure = "minecraft:structure",
    MoonBrightness = "minecraft:moon_brightness",
    Biome = "minecraft:biome",
}

impl Registered for SpawnConditionType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:spawn_condition_type"));
}
