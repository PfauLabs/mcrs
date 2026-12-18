use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum ChunkGeneratorType;
    Noise = "minecraft:noise",
    Flat = "minecraft:flat",
    Debug = "minecraft:debug",
}

impl Registered for ChunkGeneratorType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/chunk_generator"));
}
