use mcrs_minecraft_resource::{ResourceKey, rl};

pub const CLASSIC: ResourceKey<'static, crate::registry_keys::ChickenSoundVariant> =
    ResourceKey::new(rl!("minecraft:classic"));
pub const PICKY: ResourceKey<'static, crate::registry_keys::ChickenSoundVariant> =
    ResourceKey::new(rl!("minecraft:picky"));
