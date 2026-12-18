use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum StructureType;
    BuriedTreasure = "minecraft:buried_treasure",
    DesertPyramid = "minecraft:desert_pyramid",
    EndCity = "minecraft:end_city",
    Fortress = "minecraft:fortress",
    Igloo = "minecraft:igloo",
    Jigsaw = "minecraft:jigsaw",
    JungleTemple = "minecraft:jungle_temple",
    Mineshaft = "minecraft:mineshaft",
    NetherFossil = "minecraft:nether_fossil",
    OceanMonument = "minecraft:ocean_monument",
    OceanRuin = "minecraft:ocean_ruin",
    RuinedPortal = "minecraft:ruined_portal",
    Shipwreck = "minecraft:shipwreck",
    Stronghold = "minecraft:stronghold",
    SwampHut = "minecraft:swamp_hut",
    WoodlandMansion = "minecraft:woodland_mansion",
}

impl Registered for StructureType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/structure_type"));
}
