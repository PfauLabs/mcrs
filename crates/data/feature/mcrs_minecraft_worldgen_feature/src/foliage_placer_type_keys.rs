use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum FoliagePlacerType;
    BlobFoliagePlacer = "minecraft:blob_foliage_placer",
    SpruceFoliagePlacer = "minecraft:spruce_foliage_placer",
    PineFoliagePlacer = "minecraft:pine_foliage_placer",
    AcaciaFoliagePlacer = "minecraft:acacia_foliage_placer",
    BushFoliagePlacer = "minecraft:bush_foliage_placer",
    FancyFoliagePlacer = "minecraft:fancy_foliage_placer",
    JungleFoliagePlacer = "minecraft:jungle_foliage_placer",
    MegaPineFoliagePlacer = "minecraft:mega_pine_foliage_placer",
    DarkOakFoliagePlacer = "minecraft:dark_oak_foliage_placer",
    RandomSpreadFoliagePlacer = "minecraft:random_spread_foliage_placer",
    CherryFoliagePlacer = "minecraft:cherry_foliage_placer",
    PoplarFoliagePlacer = "minecraft:poplar_foliage_placer",
}

impl Registered for FoliagePlacerType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:worldgen/foliage_placer_type"));
}
