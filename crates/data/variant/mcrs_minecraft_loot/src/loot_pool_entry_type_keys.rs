use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum LootPoolEntryType;
    Empty = "minecraft:empty",
    Item = "minecraft:item",
    LootTable = "minecraft:loot_table",
    Dynamic = "minecraft:dynamic",
    Tag = "minecraft:tag",
    Slots = "minecraft:slots",
    Alternatives = "minecraft:alternatives",
    Sequence = "minecraft:sequence",
    Group = "minecraft:group",
}

impl Registered for LootPoolEntryType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:loot_pool_entry_type"));
}
