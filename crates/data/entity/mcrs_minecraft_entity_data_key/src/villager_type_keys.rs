use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum VillagerType;
    Desert = "minecraft:desert",
    Jungle = "minecraft:jungle",
    Plains = "minecraft:plains",
    Savanna = "minecraft:savanna",
    Snow = "minecraft:snow",
    Swamp = "minecraft:swamp",
    Taiga = "minecraft:taiga",
}

impl Registered for VillagerType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:villager_type"));
}
