use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum BiomeSourceType;
    Fixed = "minecraft:fixed",
    MultiNoise = "minecraft:multi_noise",
    Checkerboard = "minecraft:checkerboard",
    TheEnd = "minecraft:the_end",
}

impl Registered for BiomeSourceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/biome_source"));
}
