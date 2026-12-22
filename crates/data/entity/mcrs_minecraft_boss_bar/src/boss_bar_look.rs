use mcrs_minecraft_wire::{Decode, Encode};

use crate::boss_bar_color::BossBarColor;
use crate::boss_bar_style::BossBarStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Encode, Decode)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct BossBarLook {
    pub color: BossBarColor,
    pub style: BossBarStyle,
}
