use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::error::BevyError;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity::EntityTeleported;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity::Velocity;
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_motion_state::OnGround;

use crate::Contacts;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityTeleportRequest {
    pub entity: Entity,
    pub position: DVec3,
    pub rotation: Rotation,
    pub body_yaw: TeleportBodyYaw,
    pub velocity: TeleportVelocity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportBodyYaw {
    Keep,
    FollowRotation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TeleportVelocity {
    Keep,
    Set(DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportRefusal {
    NoEntity,
    Player,
    NoMotion,
    OutOfWorld,
    NotFinite,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeleportEnds {
    pub from: Transform,
    pub to: Transform,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct EntityTeleportChange {
    entity: Entity,
    ends: TeleportEnds,
    pub cancelled: bool,
}

impl EntityTeleportChange {
    #[must_use]
    pub const fn ends(&self) -> TeleportEnds {
        self.ends
    }
}

impl From<TeleportRefusal> for BevyError {
    fn from(refusal: TeleportRefusal) -> Self {
        BevyError::warning(match refusal {
            TeleportRefusal::NoEntity => "a teleport names no entity",
            TeleportRefusal::Player => "a player is not moved by an entity teleport",
            TeleportRefusal::NoMotion => "a teleport names an entity without motion",
            TeleportRefusal::OutOfWorld => "a teleport states a position outside the world",
            TeleportRefusal::NotFinite => "a teleport states a number that is not finite",
            TeleportRefusal::Cancelled => {
                return BevyError::debug("an observer cancelled the teleport");
            }
        })
    }
}

impl Command for EntityTeleportRequest {
    type Out = Result<(), TeleportRefusal>;

    fn apply(self, world: &mut World) -> Result<(), TeleportRefusal> {
        let Self {
            entity,
            position,
            rotation,
            body_yaw,
            velocity,
        } = self;
        let speed_is_finite = match velocity {
            TeleportVelocity::Keep => true,
            TeleportVelocity::Set(velocity) => velocity.is_finite(),
        };
        if !within_world_bounds(position) {
            return Err(TeleportRefusal::OutOfWorld);
        }
        if !(rotation.yaw().is_finite() && rotation.pitch().is_finite() && speed_is_finite) {
            return Err(TeleportRefusal::NotFinite);
        }
        let Ok(moved) = world.get_entity(entity) else {
            return Err(TeleportRefusal::NoEntity);
        };
        if moved.contains::<Player>() {
            return Err(TeleportRefusal::Player);
        }
        if !moved.contains::<Contacts>() {
            return Err(TeleportRefusal::NoMotion);
        }
        let Some(&from) = moved.get::<Transform>() else {
            return Err(TeleportRefusal::NoMotion);
        };
        let mut change = EntityTeleportChange {
            entity,
            ends: TeleportEnds {
                from,
                to: Transform {
                    translation: position,
                    rotation,
                },
            },
            cancelled: false,
        };
        world.trigger_ref(&mut change);
        if change.cancelled {
            return Err(TeleportRefusal::Cancelled);
        }
        let Ok(mut moved) = world.get_entity_mut(entity) else {
            return Err(TeleportRefusal::NoEntity);
        };
        if let Some(mut held) = moved.get_mut::<Transform>() {
            held.set_if_neq(change.ends().to);
        }
        if let TeleportVelocity::Set(velocity) = velocity
            && let Some(mut held) = moved.get_mut::<Velocity>()
        {
            held.set_if_neq(Velocity(velocity));
        }
        if let Some(mut held) = moved.get_mut::<OnGround>() {
            held.set_if_neq(OnGround(true));
        }
        if let Some(mut held) = moved.get_mut::<BodyRotation>() {
            let body_yaw = match body_yaw {
                TeleportBodyYaw::Keep => held.body_yaw,
                TeleportBodyYaw::FollowRotation => rotation.yaw(),
            };
            held.set_if_neq(BodyRotation {
                head_yaw: rotation.yaw(),
                body_yaw,
            });
        }
        world.trigger(EntityTeleported { entity });
        Ok(())
    }
}
