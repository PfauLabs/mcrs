use mcrs_minecraft_resource::{ResourceKey, rl};

pub const OVERWORLD: ResourceKey<'static, crate::registry_keys::WorldClock> =
    ResourceKey::new(rl!("minecraft:overworld"));
pub const THE_END: ResourceKey<'static, crate::registry_keys::WorldClock> =
    ResourceKey::new(rl!("minecraft:the_end"));
