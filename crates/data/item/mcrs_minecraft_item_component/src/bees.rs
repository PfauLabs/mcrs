use alloc::vec::Vec;

use crate::EntityData;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Bees(pub Vec<BeeOccupant>);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BeeOccupant {
    pub entity_data: EntityData,
    pub ticks_in_hive: i32,
    pub min_ticks_in_hive: i32,
}

impl EntityForm for Bees {}
