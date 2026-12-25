use mcrs_minecraft_loot_condition::NamedEntries;

use crate::table::EnchantmentEffects;

#[derive(Debug)]
pub struct EffectInputs<'a, W> {
    pub effects: &'a EnchantmentEffects,
    pub named: &'a NamedEntries,
    pub world: &'a W,
}
