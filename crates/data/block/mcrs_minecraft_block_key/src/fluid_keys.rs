use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum Fluid;
    Empty = "minecraft:empty",
    Water = "minecraft:water",
    Lava = "minecraft:lava",
}

impl Registered for Fluid {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:fluid"));
}
