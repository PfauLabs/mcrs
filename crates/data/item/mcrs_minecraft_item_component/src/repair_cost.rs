use crate::Neutral;
use crate::entity_form::EntityForm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct RepairCost(pub i32);

impl RepairCost {
    #[must_use]
    pub const fn new(value: i32) -> Option<Self> {
        if value >= 0 { Some(Self(value)) } else { None }
    }
}

impl EntityForm for RepairCost {
    const NEUTRAL: Option<&'static Self> = Some(<Self as Neutral>::NEUTRAL);
}

impl Neutral for RepairCost {
    const NEUTRAL: &'static Self = &Self(0);
}
