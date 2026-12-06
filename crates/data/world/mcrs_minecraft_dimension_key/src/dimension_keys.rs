use mcrs_minecraft_resource::{ResourceKey, rl};

pub const OVERWORLD: ResourceKey<'static, crate::registry_keys::Dimension> =
    ResourceKey::new(rl!("minecraft:overworld"));
pub const THE_END: ResourceKey<'static, crate::registry_keys::Dimension> =
    ResourceKey::new(rl!("minecraft:the_end"));
pub const THE_NETHER: ResourceKey<'static, crate::registry_keys::Dimension> =
    ResourceKey::new(rl!("minecraft:the_nether"));
