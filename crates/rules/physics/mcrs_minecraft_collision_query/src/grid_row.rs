use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridRow {
    pub position: DVec3,
    pub previous: DVec3,
    pub half_width: f32,
    pub height: f32,
    pub key: EntityUuid,
    pub id: EntityId,
    pub root_vehicle: EntityId,
    pub team: TeamSlot,
    pub flags: GridFlags,
    pub push_targets: PushTargets,
}

impl GridRow {
    #[must_use]
    pub fn bounds(&self) -> Aabb {
        Aabb::of_body(self.position, self.half_width * 2.0, self.height)
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct GridFlags: u8 {
        const PUSHABLE = 1 << 0;
        const SPECTATOR = 1 << 1;
        const NO_PHYSICS = 1 << 2;
        const CARRIES_PASSENGER = 1 << 3;
        const IS_PASSENGER = 1 << 4;
        const PLAYER = 1 << 5;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PushTargets {
    #[default]
    None,
    Each,
    NotPlayers,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TeamSlot {
    pub team: Option<u16>,
    pub rule: CollisionRule,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CollisionRule {
    #[default]
    Always,
    Never,
    PushOtherTeams,
    PushOwnTeam,
}
