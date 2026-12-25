use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::enchanted_hit::EnchantedHit;
use crate::table::EnchantmentEffects;

#[must_use]
pub fn attack_damage<R: Random>(
    _effects: &EnchantmentEffects,
    _named: &NamedEntries,
    _weapon: &Enchantments<'_>,
    _hit: EnchantedHit,
    value: f32,
    _random: &mut R,
    _scratch: &mut PredicateScratch,
) -> f32 {
    value
}
