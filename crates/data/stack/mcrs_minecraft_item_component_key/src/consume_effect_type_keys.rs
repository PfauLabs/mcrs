use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum ConsumeEffectType;
    ApplyEffects = "minecraft:apply_effects",
    RemoveEffects = "minecraft:remove_effects",
    ClearAllEffects = "minecraft:clear_all_effects",
    TeleportRandomly = "minecraft:teleport_randomly",
    PlaySound = "minecraft:play_sound",
}

impl Registered for ConsumeEffectType {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:consume_effect_type"));
}
