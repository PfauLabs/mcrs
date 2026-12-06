use mcrs_minecraft_resource::{ResourceKey, rl};

pub const BIG: ResourceKey<'static, crate::registry_keys::PigSoundVariant> =
    ResourceKey::new(rl!("minecraft:big"));
pub const CLASSIC: ResourceKey<'static, crate::registry_keys::PigSoundVariant> =
    ResourceKey::new(rl!("minecraft:classic"));
pub const MINI: ResourceKey<'static, crate::registry_keys::PigSoundVariant> =
    ResourceKey::new(rl!("minecraft:mini"));
