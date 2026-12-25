use mcrs_minecraft_wire::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum MainArm {
    Left,
    #[default]
    Right,
}
