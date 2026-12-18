use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum PosRuleTestType;
    AlwaysTrue = "minecraft:always_true",
    LinearPos = "minecraft:linear_pos",
    AxisAlignedLinearPos = "minecraft:axis_aligned_linear_pos",
}

impl Registered for PosRuleTestType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:pos_rule_test"));
}
