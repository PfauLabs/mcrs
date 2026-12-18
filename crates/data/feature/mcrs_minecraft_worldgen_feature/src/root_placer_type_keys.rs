use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum RootPlacerType;
    MangroveRootPlacer = "minecraft:mangrove_root_placer",
}

impl Registered for RootPlacerType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/root_placer_type"));
}
