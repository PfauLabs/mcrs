use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum StructurePlacementType;
    ConcentricRings = "minecraft:concentric_rings",
    DimensionOrigin = "minecraft:dimension_origin",
    RandomSpread = "minecraft:random_spread",
}

impl Registered for StructurePlacementType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/structure_placement"));
}
