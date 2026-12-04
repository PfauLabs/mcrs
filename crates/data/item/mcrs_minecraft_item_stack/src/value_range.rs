use core::ops::RangeInclusive;

use mcrs_minecraft_item_component::Count;

pub(crate) const NOT_NEGATIVE: RangeInclusive<i32> = 0..=i32::MAX;
pub(crate) const POSITIVE: RangeInclusive<i32> = 1..=i32::MAX;
pub(crate) const STACK_SIZE: RangeInclusive<i32> = 1..=Count::MAX as i32;
pub(crate) const OMINOUS_AMPLIFIER: RangeInclusive<i32> = 0..=4;
