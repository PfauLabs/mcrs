#[doc(hidden)]
#[macro_export]
macro_rules! for_each_builtin {
    ($callback:ident) => {
        $callback! {
            RepairCost => "repair_cost",
            EnchantmentGlintOverride => "enchantment_glint_override",
            ChargedProjectiles => "charged_projectiles",
            BundleContents => "bundle_contents",
            Bees => "bees",
        }
    };
}
