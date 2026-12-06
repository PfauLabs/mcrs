use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

pub enum DecoratedPotPattern {}

pub const DECORATED_POT_PATTERN: RegistryKey<crate::registry_keys::DecoratedPotPattern> =
    <crate::registry_keys::DecoratedPotPattern as Registered>::REGISTRY;
impl Registered for crate::registry_keys::DecoratedPotPattern {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:decorated_pot_pattern"));
}
