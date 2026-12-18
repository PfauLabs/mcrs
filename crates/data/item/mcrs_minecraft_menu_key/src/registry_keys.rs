use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const MENU: RegistryKey<crate::menu_keys::MenuType> =
    <crate::menu_keys::MenuType as Registered>::REGISTRY;
