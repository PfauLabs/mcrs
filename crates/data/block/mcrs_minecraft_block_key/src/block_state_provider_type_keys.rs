use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum BlockStateProviderType;
    CopyProperties = "minecraft:copy_properties",
    DualNoise = "minecraft:dual_noise",
    Noise = "minecraft:noise",
    NoiseThreshold = "minecraft:noise_threshold",
    RandomBlock = "minecraft:random_block",
    RandomizedInt = "minecraft:randomized_int",
    Rotated = "minecraft:rotated",
    RuleBased = "minecraft:rule_based",
    Simple = "minecraft:simple",
    Weighted = "minecraft:weighted",
}

impl Registered for BlockStateProviderType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/block_state_provider_type"));
}
