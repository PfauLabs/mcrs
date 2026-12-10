use alloc::vec::Vec;

use crate::StewEffect;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct SuspiciousStewEffects(pub Vec<StewEffect>);

impl EntityForm for SuspiciousStewEffects {}
