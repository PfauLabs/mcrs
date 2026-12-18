use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum StatType;
    Mined = "minecraft:mined",
    Crafted = "minecraft:crafted",
    Used = "minecraft:used",
    Broken = "minecraft:broken",
    PickedUp = "minecraft:picked_up",
    Dropped = "minecraft:dropped",
    Killed = "minecraft:killed",
    KilledBy = "minecraft:killed_by",
    Custom = "minecraft:custom",
}

impl Registered for StatType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:stat_type"));
}
