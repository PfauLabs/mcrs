use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum BannerPattern {}

pub const BANNER_PATTERN: RegistryKey<crate::registry_keys::BannerPattern> =
    <crate::registry_keys::BannerPattern as Registered>::REGISTRY;
impl Registered for crate::registry_keys::BannerPattern {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:banner_pattern"));
}
