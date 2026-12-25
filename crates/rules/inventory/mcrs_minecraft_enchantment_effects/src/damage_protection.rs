use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::conditional::for_each_passing;
use crate::effect_inputs::EffectInputs;
use crate::enchanted_hit::{EnchantedHit, HitWorld};
use crate::table::EnchantmentEffects;
use crate::value::apply_value_effect;

#[must_use]
pub fn damage_protection<'a, R: Random>(
    effects: &EnchantmentEffects,
    named: &NamedEntries,
    equipment: impl IntoIterator<Item = (EquipmentSlot, Enchantments<'a>)>,
    hit: EnchantedHit,
    random: &mut R,
    scratch: &mut PredicateScratch,
) -> f32 {
    let Some(mut context) = hit.context() else {
        return 0.0;
    };
    let inputs = EffectInputs {
        effects,
        named,
        world: &HitWorld(hit),
    };
    let mut protection = 0.0;
    for (slot, enchantments) in equipment {
        for_each_passing(
            &inputs,
            &enchantments,
            |enchantment| {
                if enchantment.slots.contains(&slot) {
                    &enchantment.damage_protection
                } else {
                    &[]
                }
            },
            &mut context,
            random,
            scratch,
            |_, level, effect, random| {
                protection = apply_value_effect(effect, level, protection, random);
            },
        );
    }
    protection
}
