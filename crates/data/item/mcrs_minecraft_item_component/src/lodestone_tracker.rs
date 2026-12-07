use crate::DimensionPos;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct LodestoneTracker {
    pub target: Option<DimensionPos>,
    pub tracked: bool,
}

impl EntityForm for LodestoneTracker {}
