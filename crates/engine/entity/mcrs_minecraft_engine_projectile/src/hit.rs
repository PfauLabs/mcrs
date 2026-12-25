use bevy_ecs::entity::{ContainsEntity, Entity};
use bevy_ecs::event::EntityEvent;
use glam::DVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Struck {
    Entity(HitTarget),
    Block {
        block: BlockPos,
        face: Option<Direction>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectileOwner {
    pub entity: Option<Entity>,
    pub key: EntityUuid,
    pub player: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitState {
    Open,
    Claimed,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct ProjectileHit {
    #[event_target]
    pub entity: Entity,
    pub owner: Option<ProjectileOwner>,
    pub struck: Struck,
    pub point: DVec3,
    pub velocity: DVec3,
    pub(crate) state: HitState,
}

impl ProjectileHit {
    #[must_use]
    pub const fn state(&self) -> HitState {
        self.state
    }
}

impl ContainsEntity for ProjectileHit {
    fn entity(&self) -> Entity {
        self.entity
    }
}

#[derive(EntityEvent, Debug)]
pub struct ProjectileHitCheck {
    #[event_target]
    hit: ProjectileHit,
    denied: bool,
}

impl ProjectileHitCheck {
    pub(crate) const fn new(hit: ProjectileHit) -> Self {
        Self { hit, denied: false }
    }

    #[must_use]
    pub const fn hit(&self) -> &ProjectileHit {
        &self.hit
    }

    pub const fn deny(&mut self) {
        self.denied = true;
    }

    pub(crate) const fn is_denied(&self) -> bool {
        self.denied
    }
}

#[derive(EntityEvent, Debug)]
pub struct ProjectileHitClaim {
    #[event_target]
    hit: ProjectileHit,
}

impl ProjectileHitClaim {
    pub(crate) const fn new(hit: ProjectileHit) -> Self {
        Self { hit }
    }

    #[must_use]
    pub const fn hit(&self) -> &ProjectileHit {
        &self.hit
    }

    #[must_use]
    pub const fn claim(&mut self) -> bool {
        let first = matches!(self.hit.state, HitState::Open);
        self.hit.state = HitState::Claimed;
        first
    }
}
