use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{
    ConditionEvaluation, LootContext, LootInputs, NamedEntries, Tool,
};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::table::EnchantmentEffects;
use crate::value::apply_value_effect;

#[must_use]
pub fn damage_amount<R: Random>(
    effects: &EnchantmentEffects,
    named: &NamedEntries,
    stack: &ItemStack,
    enchantments: &Enchantments<'_>,
    amount: i32,
    random: &mut R,
) -> i32 {
    if amount <= 0 {
        return amount;
    }
    let Some(mut context) = LootContext::<()>::try_new(ContextKeySet::EnchantedItem) else {
        return amount;
    };
    context.tool = Some(Tool::Stack(stack));
    let world = BlockHost::<_, ()>::new(|_| None);
    let mut scratch = PredicateScratch::default();
    let mut value = amount as f32;
    for entry in enchantments.iter() {
        let Some(baked) = effects.of(entry.enchantment) else {
            continue;
        };
        let level = i32::from(entry.level.get());
        context.enchantment_level = Some(level);
        for conditional in &baked.item_damage {
            let passes = conditional
                .requirements
                .as_ref()
                .is_none_or(|requirements| {
                    let inputs = LootInputs {
                        named,
                        context: &context,
                        world: &world,
                    };
                    ConditionEvaluation::new(inputs, random, &mut scratch).test(requirements)
                });
            if passes {
                value = apply_value_effect(&conditional.effect, level, value, random);
            }
        }
    }
    value as i32
}
