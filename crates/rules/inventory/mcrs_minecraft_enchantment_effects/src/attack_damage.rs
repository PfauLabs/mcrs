use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::conditional::for_each_passing;
use crate::effect_inputs::EffectInputs;
use crate::enchanted_hit::{EnchantedHit, HitWorld};
use crate::table::EnchantmentEffects;
use crate::value::apply_value_effect;

#[must_use]
pub fn attack_damage<R: Random>(
    effects: &EnchantmentEffects,
    named: &NamedEntries,
    weapon: &Enchantments<'_>,
    hit: EnchantedHit,
    value: f32,
    random: &mut R,
    scratch: &mut PredicateScratch,
) -> f32 {
    let Some(mut context) = hit.context() else {
        return value;
    };
    let inputs = EffectInputs {
        effects,
        named,
        world: &HitWorld(hit),
    };
    let mut value = value;
    for_each_passing(
        &inputs,
        weapon,
        |enchantment| &enchantment.damage,
        &mut context,
        random,
        scratch,
        |_, level, effect, random| value = apply_value_effect(effect, level, value, random),
    );
    value
}
