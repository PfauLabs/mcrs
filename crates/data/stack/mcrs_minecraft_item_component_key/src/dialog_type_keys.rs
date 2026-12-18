use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum DialogType;
    Notice = "minecraft:notice",
    ServerLinks = "minecraft:server_links",
    DialogList = "minecraft:dialog_list",
    MultiAction = "minecraft:multi_action",
    Confirmation = "minecraft:confirmation",
}

impl Registered for DialogType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dialog_type"));
}
