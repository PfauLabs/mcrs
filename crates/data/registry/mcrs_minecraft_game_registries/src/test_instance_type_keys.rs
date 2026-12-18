use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum TestInstanceType;
    BlockBased = "minecraft:block_based",
    Function = "minecraft:function",
}

impl Registered for TestInstanceType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:test_instance_type"));
}
