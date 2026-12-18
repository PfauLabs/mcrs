use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum CarverType;
    Cave = "minecraft:cave",
    Canyon = "minecraft:canyon",
}

impl Registered for CarverType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/carver_type"));
}
