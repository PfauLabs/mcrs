use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum MaterialConditionType;
    Biome = "minecraft:biome",
    NoiseThreshold = "minecraft:noise_threshold",
    VerticalGradient = "minecraft:vertical_gradient",
    YAbove = "minecraft:y_above",
    Water = "minecraft:water",
    Temperature = "minecraft:temperature",
    Steep = "minecraft:steep",
    Not = "minecraft:not",
    Hole = "minecraft:hole",
    AbovePreliminarySurface = "minecraft:above_preliminary_surface",
    StoneDepth = "minecraft:stone_depth",
}

impl Registered for MaterialConditionType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/material_condition_type"));
}
