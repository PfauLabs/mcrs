use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum SlotSourceType;
    Group = "minecraft:group",
    Filtered = "minecraft:filtered",
    LimitSlots = "minecraft:limit_slots",
    SlotRange = "minecraft:slot_range",
    Contents = "minecraft:contents",
    Empty = "minecraft:empty",
}

impl Registered for SlotSourceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:slot_source_type"));
}
