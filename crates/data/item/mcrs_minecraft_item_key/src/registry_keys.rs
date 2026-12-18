use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const ITEM: RegistryKey<crate::item_keys::Item> =
    <crate::item_keys::Item as Registered>::REGISTRY;
