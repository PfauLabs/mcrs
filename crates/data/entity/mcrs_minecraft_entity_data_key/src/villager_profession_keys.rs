use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum VillagerProfession;
    None = "minecraft:none",
    Armorer = "minecraft:armorer",
    Butcher = "minecraft:butcher",
    Cartographer = "minecraft:cartographer",
    Cleric = "minecraft:cleric",
    Farmer = "minecraft:farmer",
    Fisherman = "minecraft:fisherman",
    Fletcher = "minecraft:fletcher",
    Leatherworker = "minecraft:leatherworker",
    Librarian = "minecraft:librarian",
    Mason = "minecraft:mason",
    Nitwit = "minecraft:nitwit",
    Shepherd = "minecraft:shepherd",
    Toolsmith = "minecraft:toolsmith",
    Weaponsmith = "minecraft:weaponsmith",
}

impl Registered for VillagerProfession {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:villager_profession"));
}
