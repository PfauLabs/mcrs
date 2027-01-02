use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_entity_visual::Living;
use mcrs_minecraft_motion_state::Rotation;
use mcrs_minecraft_protocol_serverbound::MoveFlags;

use crate::movement_input::MovementInput;

pub const TICKS_PER_SECOND: f64 = 20.0;

const SILENT_DISTANCE: f64 = 2.0e-4;
const TICKS_BETWEEN_POSITIONS: u8 = 20;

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
    StatusOnly,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LastSentMovement {
    position: DVec3,
    rotation: Rotation,
    flags: MoveFlags,
    ticks_since_position: u8,
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LastSentInput(Option<MovementInput>);

impl LastSentInput {
    #[must_use]
    pub fn sent(input: MovementInput) -> Self {
        Self(Some(input))
    }
}

impl LastSentMovement {
    pub fn tick(
        &mut self,
        position: DVec3,
        rotation: Rotation,
        flags: MoveFlags,
    ) -> Option<MovePacket> {
        self.ticks_since_position = self.ticks_since_position.saturating_add(1);
        let moved = position.distance_squared(self.position) > SILENT_DISTANCE * SILENT_DISTANCE
            || self.ticks_since_position >= TICKS_BETWEEN_POSITIONS;
        let turned = rotation != self.rotation;
        let changed_flags = flags != self.flags;
        if moved {
            self.position = position;
            self.ticks_since_position = 0;
        }
        self.rotation = rotation;
        self.flags = flags;
        match (moved, turned) {
            (true, true) => Some(MovePacket::PosRot),
            (true, false) => Some(MovePacket::Pos),
            (false, true) => Some(MovePacket::Rot),
            (false, false) => changed_flags.then_some(MovePacket::StatusOnly),
        }
    }
}

#[derive(Resource, Clone, Copy)]
pub struct LookOverride(pub Rotation);

#[derive(Resource, Clone, Copy)]
pub struct PositionOverride(pub DVec3);

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LocalPlayerTick;
