use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum IntProviderType;
    Constant = "minecraft:constant",
    Uniform = "minecraft:uniform",
    BiasedToBottom = "minecraft:biased_to_bottom",
    VeryBiasedToBottom = "minecraft:very_biased_to_bottom",
    Clamped = "minecraft:clamped",
    WeightedList = "minecraft:weighted_list",
    ClampedNormal = "minecraft:clamped_normal",
    Trapezoid = "minecraft:trapezoid",
}

impl Registered for IntProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:int_provider_type"));
}
