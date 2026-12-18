use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum ChunkStatus;
    Empty = "minecraft:empty",
    StructureStarts = "minecraft:structure_starts",
    StructureReferences = "minecraft:structure_references",
    NoiseBiomes = "minecraft:noise_biomes",
    Biomes = "minecraft:biomes",
    Terrain = "minecraft:terrain",
    Features = "minecraft:features",
    InitializeLight = "minecraft:initialize_light",
    Light = "minecraft:light",
    Spawn = "minecraft:spawn",
    Full = "minecraft:full",
}

impl Registered for ChunkStatus {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:chunk_status"));
}
