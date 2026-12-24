use bevy_ecs::event::Event;

use crate::SlotRef;

#[derive(Event, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlotResend {
    pub slot: SlotRef,
}
