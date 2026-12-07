use crate::ArgbColor;
use crate::entity_form::EntityForm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct DyedColor(pub ArgbColor);

impl EntityForm for DyedColor {}
