use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{LootContext, LootWorld, Tool};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::conditional::for_each_passing;
use crate::effect_inputs::EffectInputs;
use crate::value::apply_value_effect;

#[must_use]
pub fn item_damage<W: LootWorld<()>, R: Random>(
    inputs: &EffectInputs<'_, W>,
    stack: &ItemStack,
    enchantments: &Enchantments<'_>,
    amount: i32,
    random: &mut R,
    scratch: &mut PredicateScratch,
) -> i32 {
    if amount <= 0 {
        return amount;
    }
    let Some(mut context) = LootContext::<()>::try_new(ContextKeySet::EnchantedItem) else {
        return amount;
    };
    context.tool = Some(Tool::Stack(stack));
    let mut value = amount as f32;
    for_each_passing(
        inputs,
        enchantments,
        |enchantment| &enchantment.item_damage,
        &mut context,
        random,
        scratch,
        |_, level, effect, random| value = apply_value_effect(effect, level, value, random),
    );
    value as i32
}
