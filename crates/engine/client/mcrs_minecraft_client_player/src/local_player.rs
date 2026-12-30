use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_entity_visual::Living;

use crate::movement_input::MovementInput;

pub const TICKS_PER_SECOND: f64 = 20.0;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalPlayerAvatar;

#[must_use]
pub fn local_player_death_ended(avatar: Query<&Living, With<LocalPlayerAvatar>>) -> bool {
    avatar.single().is_ok_and(Living::death_ended)
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sprint {
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovePacket {
    PosRot,
    Pos,
    Rot,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LastSentMovement(Option<SentMovement>);

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LastSentInput(Option<MovementInput>);

impl LastSentInput {
    #[must_use]
    pub fn sent(input: MovementInput) -> Self {
        Self(Some(input))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SentMovement {
    position: DVec3,
    rotation: Rotation,
}

impl LastSentMovement {
    pub fn place(&mut self, position: DVec3, rotation: Rotation) {
        self.0 = Some(SentMovement { position, rotation });
    }

    pub fn tick(&mut self, position: DVec3, rotation: Rotation) -> Option<MovePacket> {
        let last = self.0.as_mut()?;
        let moved = position != last.position;
        let turned = rotation != last.rotation;
        *last = SentMovement { position, rotation };
        match (moved, turned) {
            (true, true) => Some(MovePacket::PosRot),
            (true, false) => Some(MovePacket::Pos),
            (false, true) => Some(MovePacket::Rot),
            (false, false) => None,
        }
    }
}

#[derive(Resource, Clone, Copy)]
pub struct LookOverride {
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Resource, Clone, Copy)]
pub struct PositionOverride(pub DVec3);

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LocalPlayerTick;
