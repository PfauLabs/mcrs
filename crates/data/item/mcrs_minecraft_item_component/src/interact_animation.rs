use crate::SwingAnimation;
use crate::entity_form::EntityForm;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct InteractAnimation(pub SwingAnimation);

impl EntityForm for InteractAnimation {}
