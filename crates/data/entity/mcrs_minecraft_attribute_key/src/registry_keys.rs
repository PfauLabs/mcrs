use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const ATTRIBUTE: RegistryKey<crate::attribute_keys::Attribute> =
    <crate::attribute_keys::Attribute as Registered>::REGISTRY;
