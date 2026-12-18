use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const POTION: RegistryKey<crate::potion_keys::Potion> =
    <crate::potion_keys::Potion as Registered>::REGISTRY;
