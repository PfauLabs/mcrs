use mcrs_minecraft_resource::{ResourceKey, rl};

pub const CLASSIC: ResourceKey<'static, crate::registry_keys::CatSoundVariant> =
    ResourceKey::new(rl!("minecraft:classic"));
pub const ROYAL: ResourceKey<'static, crate::registry_keys::CatSoundVariant> =
    ResourceKey::new(rl!("minecraft:royal"));
