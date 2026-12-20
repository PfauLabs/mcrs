use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Prototypes;

#[must_use]
pub fn enchanted(
    stack: ItemStack,
    levels: &[EnchantmentLevel],
    names: &impl NameLookup,
    prototypes: &(impl Prototypes + ?Sized),
) -> Option<ItemStack> {
    stack
        .set_typed(Enchantments::new(levels)?, names, prototypes)
        .ok()
}
