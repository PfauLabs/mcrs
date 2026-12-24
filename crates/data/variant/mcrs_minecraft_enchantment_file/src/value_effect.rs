use alloc::boxed::Box;
use alloc::vec::Vec;

use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;

#[data_value(registry = mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::EnchantmentValueEffectType)]
#[derive(Debug, Clone, PartialEq)]
pub enum ValueEffect {
    AllOf {
        effects: Vec<ValueEffect>,
    },
    Add {
        value: LevelBasedValue,
    },
    Multiply {
        factor: LevelBasedValue,
    },
    RemoveBinomial {
        chance: LevelBasedValue,
    },
    Exponential {
        base: Box<LevelBasedValue>,
        exponent: Box<LevelBasedValue>,
    },
    Set {
        value: LevelBasedValue,
    },
}

mcrs_minecraft_registries::resolve_as_is!(ValueEffect);
