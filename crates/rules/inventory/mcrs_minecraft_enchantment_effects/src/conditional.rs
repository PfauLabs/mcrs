use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_loot_condition::{ConditionEvaluation, LootContext, LootInputs, LootWorld};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource_id::Id;

use crate::effect_inputs::EffectInputs;
use crate::table::{BakedConditional, BakedEnchantment};

pub(crate) fn for_each_passing<'e, E: Copy + PartialEq, W: LootWorld<E>, R: Random, A: 'e>(
    inputs: &EffectInputs<'e, W>,
    enchantments: &Enchantments<'_>,
    component: impl Fn(&BakedEnchantment) -> &[BakedConditional<A>],
    context: &mut LootContext<'_, E>,
    random: &mut R,
    scratch: &mut PredicateScratch,
    mut apply: impl FnMut(Id<Enchantment>, i32, &'e A, &mut R),
) {
    for entry in enchantments.iter() {
        let Some(baked) = inputs.effects.of(entry.enchantment) else {
            continue;
        };
        let level = i32::from(entry.level.get());
        context.enchantment_level = Some(level);
        for conditional in component(baked) {
            let passes = conditional
                .requirements
                .as_ref()
                .is_none_or(|requirements| {
                    let loot = LootInputs {
                        named: inputs.named,
                        context: &*context,
                        world: inputs.world,
                    };
                    ConditionEvaluation::new(loot, random, scratch).test(requirements)
                });
            if passes {
                apply(entry.enchantment, level, &conditional.effect, random);
            }
        }
    }
}
