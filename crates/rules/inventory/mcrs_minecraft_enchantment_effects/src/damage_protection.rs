use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_loot_condition::NamedEntries;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;

use crate::enchanted_hit::EnchantedHit;
use crate::table::EnchantmentEffects;

#[must_use]
pub fn damage_protection<'a, R: Random>(
    _effects: &EnchantmentEffects,
    _named: &NamedEntries,
    _equipment: impl IntoIterator<Item = (EquipmentSlot, Enchantments<'a>)>,
    _hit: EnchantedHit,
    _random: &mut R,
    _scratch: &mut PredicateScratch,
) -> f32 {
    0.0
}
