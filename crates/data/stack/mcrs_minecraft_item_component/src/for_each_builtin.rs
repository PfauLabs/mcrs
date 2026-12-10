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
            EnchantmentGlintOverride => "enchantment_glint_override",
            LodestoneTracker => "lodestone_tracker",
            CustomData => "custom_data",
            SuspiciousStewEffects => "suspicious_stew_effects",
            OminousBottleAmplifier => "ominous_bottle_amplifier",
            Instrument => "instrument",
            ChargedProjectiles => "charged_projectiles",
            BundleContents => "bundle_contents",
            Fireworks => "fireworks",
            BannerPatterns => "banner_patterns",
            Container => "container",
            Bees => "bees",
            ContainerLoot => "container_loot",
            AttackRange => "attack_range",
        }
    };
}
