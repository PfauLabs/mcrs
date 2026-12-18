use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum FeatureSizeType;
    TwoLayersFeatureSize = "minecraft:two_layers_feature_size",
    ThreeLayersFeatureSize = "minecraft:three_layers_feature_size",
}

impl Registered for FeatureSizeType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/feature_size_type"));
}
