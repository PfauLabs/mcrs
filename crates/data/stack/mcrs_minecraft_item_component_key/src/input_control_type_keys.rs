use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum InputControlType;
    Boolean = "minecraft:boolean",
    NumberRange = "minecraft:number_range",
    SingleOption = "minecraft:single_option",
    Text = "minecraft:text",
}

impl Registered for InputControlType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:input_control_type"));
}
