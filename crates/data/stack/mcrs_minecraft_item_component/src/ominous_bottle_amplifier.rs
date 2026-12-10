use crate::entity_form::EntityForm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct OminousBottleAmplifier(pub i32);

impl EntityForm for OminousBottleAmplifier {}
