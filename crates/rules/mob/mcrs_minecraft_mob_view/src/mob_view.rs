use crate::ControlFlags;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::FluidContact;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobView {
    pub key: EntityUuid,
    pub position: DVec3,
    pub eye_height: f32,
    pub flags: MobFlags,
    pub fluid: FluidContact,
    pub idle_time: u32,
    pub damage: Option<DamageRecord>,
    pub disabled: ControlFlags,
    pub path: Progress,
}

impl MobView {
    #[must_use]
    pub fn eye(&self) -> DVec3 {
        self.position + DVec3::Y * f64::from(self.eye_height)
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct MobFlags: u16 {
        const ALIVE = 1;
        const ON_GROUND = 1 << 1;
        const ON_FIRE = 1 << 3;
        const CONTROLLED = 1 << 4;
        const IN_FLOATABLE_WATER = 1 << 5;
        const IN_PANIC = 1 << 6;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DamageRecord {
    pub tick: u64,
    pub cause: DamageCause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageCause {
    Panic,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Progress {
    #[default]
    Idle,
    Running,
    Arrived,
    Unreachable(PathFailure),
    Stuck,
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PathFailure {
    NoWay,
    SearchLimit,
    TargetGone,
    ColumnNotLoaded,
    Refused,
    NoNavigation,
}
