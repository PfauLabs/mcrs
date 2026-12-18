use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum FloatProviderType;
    Constant = "minecraft:constant",
    Uniform = "minecraft:uniform",
    ClampedNormal = "minecraft:clamped_normal",
    Trapezoid = "minecraft:trapezoid",
}

impl Registered for FloatProviderType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:float_provider_type"));
}
