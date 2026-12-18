use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum DialogBodyType;
    Item = "minecraft:item",
    PlainMessage = "minecraft:plain_message",
}

impl Registered for DialogBodyType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:dialog_body_type"));
}
