use mcrs_minecraft_resource::{Registered, RegistryKey, rl};

mcrs_minecraft_static_registry::static_registry! {
    pub enum EnchantmentLocationBasedEffectType;
    AllOf = "minecraft:all_of",
    ApplyMobEffect = "minecraft:apply_mob_effect",
    Attribute = "minecraft:attribute",
    ChangeItemDamage = "minecraft:change_item_damage",
    DamageEntity = "minecraft:damage_entity",
    Explode = "minecraft:explode",
    Ignite = "minecraft:ignite",
    ApplyImpulse = "minecraft:apply_impulse",
    ApplyExhaustion = "minecraft:apply_exhaustion",
    PlaySound = "minecraft:play_sound",
    ReplaceBlock = "minecraft:replace_block",
    ReplaceDisk = "minecraft:replace_disk",
    RunFunction = "minecraft:run_function",
    SetBlockProperties = "minecraft:set_block_properties",
    SpawnParticles = "minecraft:spawn_particles",
    SummonEntity = "minecraft:summon_entity",
}

impl Registered for EnchantmentLocationBasedEffectType {
    const REGISTRY: RegistryKey<Self> =
        RegistryKey::new(rl!("minecraft:enchantment_location_based_effect_type"));
}
