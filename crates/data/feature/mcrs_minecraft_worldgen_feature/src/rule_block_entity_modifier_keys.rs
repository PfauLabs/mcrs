use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_registries::static_registry! {
    pub enum RuleBlockEntityModifierType;
    Clear = "minecraft:clear",
    Passthrough = "minecraft:passthrough",
    AppendStatic = "minecraft:append_static",
    AppendLoot = "minecraft:append_loot",
}

impl Registered for RuleBlockEntityModifierType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:rule_block_entity_modifier"));
}
