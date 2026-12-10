#[doc(hidden)]
#[macro_export]
macro_rules! for_each_builtin {
    ($callback:ident) => {
        $callback! {
            ItemModel => "item_model",
            RepairCost => "repair_cost",
            Food => "food",
            Tool => "tool",
            MapId => "map_id",
            MapDecorations => "map_decorations",
            Profile => "profile",
            DyedColor => "dyed_color",
            CustomModelData => "custom_model_data",
            EnchantmentGlintOverride => "enchantment_glint_override",
            BlockState => "block_state",
            LodestoneTracker => "lodestone_tracker",
            Trim => "trim",
            PotionContents => "potion_contents",
            CustomData => "custom_data",
            SuspiciousStewEffects => "suspicious_stew_effects",
            OminousBottleAmplifier => "ominous_bottle_amplifier",
            Instrument => "instrument",
            ChargedProjectiles => "charged_projectiles",
            BundleContents => "bundle_contents",
            FireworkExplosion => "firework_explosion",
            Fireworks => "fireworks",
            BannerPatterns => "banner_patterns",
            Container => "container",
            Bees => "bees",
            ContainerLoot => "container_loot",
            AttackRange => "attack_range",
        }
    };
}
