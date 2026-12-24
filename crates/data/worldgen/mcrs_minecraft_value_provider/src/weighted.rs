use mcrs_minecraft_codec::NonNegativeInt;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weighted<T> {
    pub data: T,
    pub weight: NonNegativeInt,
}
