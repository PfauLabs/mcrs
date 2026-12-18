use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum StructurePoolElementType;
    SinglePoolElement = "minecraft:single_pool_element",
    ListPoolElement = "minecraft:list_pool_element",
    FeaturePoolElement = "minecraft:feature_pool_element",
    EmptyPoolElement = "minecraft:empty_pool_element",
    LegacySinglePoolElement = "minecraft:legacy_single_pool_element",
}

impl Registered for StructurePoolElementType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/structure_pool_element"));
}
