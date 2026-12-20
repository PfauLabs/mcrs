use crate::{HealthState, HitRecordState, HurtTimersState};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HurtState {
    pub health: HealthState,
    pub timers: HurtTimersState,
    pub record: HitRecordState,
}
