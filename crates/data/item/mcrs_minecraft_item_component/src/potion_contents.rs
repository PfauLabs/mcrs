use alloc::string::String;
use alloc::vec::Vec;

use crate::EffectInstance;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct PotionContents {
    pub potion: Option<PotionId>,
    pub custom_color: Option<i32>,
    pub custom_effects: Vec<EffectInstance>,
    pub custom_name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PotionId(pub u16);

impl EntityForm for PotionContents {}
