use crate::component::common::RgbInt;
use crate::component::{
    AdditionalTradeCost, Damage, DyedColor, Enchantable, EnchantmentGlintOverride, MapId,
    MaxDamage, MaxStackSize, MinimumAttackCharge, OminousBottleAmplifier, PotionDurationScale,
    RepairCost, VillagerFood,
};
use crate::harness::Sample;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, FLOAT_ID, INT_ID};

impl Sample for AdditionalTradeCost {
    fn samples() -> Vec<Self> {
        vec![
            AdditionalTradeCost(0),
            AdditionalTradeCost(300),
            AdditionalTradeCost(-1),
        ]
    }
}

impl Sample for EnchantmentGlintOverride {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", BYTE_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            EnchantmentGlintOverride(true),
            EnchantmentGlintOverride(false),
        ]
    }
}

macro_rules! var_int_newtype_samples {
    ($($ty:ident [$($sample:expr),+ $(,)?]),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", INT_ID)]
            }

            fn samples() -> Vec<Self> {
                vec![$($ty($sample)),+]
            }
        }
    )*};
}

var_int_newtype_samples! {
    MaxStackSize [mcrs_minecraft_codec::Bounded(64), mcrs_minecraft_codec::Bounded(1), mcrs_minecraft_codec::Bounded(99)],
    MaxDamage [mcrs_minecraft_codec::Bounded(1), mcrs_minecraft_codec::Bounded(1561), mcrs_minecraft_codec::Bounded(i32::MAX)],
    Damage [mcrs_minecraft_codec::Bounded(0), mcrs_minecraft_codec::Bounded(300)],
    RepairCost [mcrs_minecraft_codec::Bounded(0), mcrs_minecraft_codec::Bounded(5), mcrs_minecraft_codec::Bounded(i32::MAX)],
    OminousBottleAmplifier [mcrs_minecraft_codec::Bounded(0), mcrs_minecraft_codec::Bounded(4)],
    MapId [mcrs_minecraft_codec::Bounded(0), mcrs_minecraft_codec::Bounded(12345), mcrs_minecraft_codec::Bounded(-1)],
    DyedColor [RgbInt(0), RgbInt(0xFF0000), RgbInt(-6265536)],
}

macro_rules! var_int_record_samples {
    ($($ty:ident { $field:ident }),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", COMPOUND_ID), (stringify!($field), INT_ID)]
            }

            fn samples() -> Vec<Self> {
                vec![
                    $ty { $field: mcrs_minecraft_codec::Bounded(1) },
                    $ty { $field: mcrs_minecraft_codec::Bounded(15) },
                    $ty { $field: mcrs_minecraft_codec::Bounded(i32::MAX) },
                ]
            }
        }
    )*};
}

var_int_record_samples! {
    Enchantable { value },
    VillagerFood { nutrition },
}

macro_rules! float_newtype_samples {
    ($($ty:ident),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", FLOAT_ID)]
            }

            fn samples() -> Vec<Self> {
                vec![$ty(0.0), $ty(0.5), $ty(1.0)]
            }
        }
    )*};
}

float_newtype_samples!(MinimumAttackCharge, PotionDurationScale);
