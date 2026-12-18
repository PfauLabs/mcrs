use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum HeightProviderType;
    Constant = "minecraft:constant",
    Uniform = "minecraft:uniform",
    BiasedToBottom = "minecraft:biased_to_bottom",
    VeryBiasedToBottom = "minecraft:very_biased_to_bottom",
    Trapezoid = "minecraft:trapezoid",
    WeightedList = "minecraft:weighted_list",
}

impl Registered for HeightProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:height_provider_type"));
}
