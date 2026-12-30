use mcrs_minecraft_codec::NonNegativeInt;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weighted<T> {
    pub data: T,
    pub weight: NonNegativeInt,
}

pub fn total_weight(weights: impl IntoIterator<Item = i32>) -> Option<i32> {
    weights.into_iter().try_fold(0i32, i32::checked_add)
}
