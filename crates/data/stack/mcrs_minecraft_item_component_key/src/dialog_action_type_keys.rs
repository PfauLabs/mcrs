use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum DialogActionType;
    OpenUrl = "minecraft:open_url",
    RunCommand = "minecraft:run_command",
    SuggestCommand = "minecraft:suggest_command",
    ShowDialog = "minecraft:show_dialog",
    ChangePage = "minecraft:change_page",
    CopyToClipboard = "minecraft:copy_to_clipboard",
    Custom = "minecraft:custom",
    DynamicRunCommand = "minecraft:dynamic/run_command",
    DynamicCustom = "minecraft:dynamic/custom",
}

impl Registered for DialogActionType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dialog_action_type"));
}
