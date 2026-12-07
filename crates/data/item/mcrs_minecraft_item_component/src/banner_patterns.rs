use alloc::vec::Vec;

use mcrs_minecraft_banner_pattern::BannerPattern;

use crate::DyeColor;
use crate::RegistryValue;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct BannerPatterns(pub Vec<BannerLayer>);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BannerLayer {
    pub pattern: RegistryValue<BannerPatternId, BannerPattern>,
    pub color: DyeColor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BannerPatternId(pub u16);

impl EntityForm for BannerPatterns {}
