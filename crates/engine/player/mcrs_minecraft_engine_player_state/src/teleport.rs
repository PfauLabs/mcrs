use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::Has;
use bevy_ecs::system::{Query, SystemParam};
use bevy_math::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_motion_state::{BodyState, OrientationState};
use mcrs_minecraft_player_motion_state::Teleport;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerLookAt, ClientboundPlayerPosition,
};

use crate::loaded_client::UnloadedClient;
use crate::saved_transform;
use mcrs_minecraft_engine_bus::{GameTime, PlayerLanding};
use mcrs_minecraft_engine_session::{PlayerSession, SentChunkView};
use mcrs_voxel::ColumnPos;

pub const MAX_XZ_BLOCKS: i32 = 30_000_000;
pub const MAX_XZ: f64 = MAX_XZ_BLOCKS as f64;
pub const MAX_Y: f64 = 20_000_000.0;

#[must_use]
pub fn within_world_bounds(position: DVec3) -> bool {
    let block = position.floor();
    (-MAX_XZ..MAX_XZ).contains(&block.x)
        && (-MAX_XZ..MAX_XZ).contains(&block.z)
        && (-MAX_Y..MAX_Y).contains(&block.y)
}

pub const OFFSET_THRESHOLD: f64 = 0.001;

pub const RESEND_INTERVAL: i64 = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub transform: Transform,
    pub position: DVec3,
    pub look: Look,
    pub flags: RelativeFlags,
    pub look_at: Option<ClientboundPlayerLookAt>,
    pub level_load: LevelLoad,
    pub kept: KeptPlayerData,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LevelLoad {
    #[default]
    Kept,
    Starts,
}

impl Arrival {
    pub fn absolute(transform: Transform) -> Self {
        Self {
            transform,
            position: transform.translation,
            look: transform.rotation.into(),
            flags: RelativeFlags::default(),
            look_at: None,
            level_load: LevelLoad::Kept,
            kept: KeptPlayerData::new()
                .with_attribute_modifiers(true)
                .with_entity_data(true),
        }
    }

    pub fn position_packet(&self, teleport_id: i32) -> ClientboundPlayerPosition {
        ClientboundPlayerPosition {
            teleport_id: VarInt(teleport_id),
            position: self.position,
            velocity: DVec3::ZERO,
            look: self.look,
            flags: self.flags,
        }
    }
}

#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct TeleportSync {
    last_id: Option<i32>,
    pending: Option<PendingTeleport>,
    #[serde(with = "saved_transform")]
    synced_transform: Transform,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PendingTeleport {
    pub id: i32,
    #[serde(with = "saved_transform")]
    pub destination: Transform,
    pub sent_at: GameTime,
    pub awaits_column: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AcceptOutcome {
    Confirmed,
    Ignored,
    Invalid,
    Mismatch { destination: Transform },
}

impl TeleportSync {
    pub fn pending(&self) -> Option<&PendingTeleport> {
        self.pending.as_ref()
    }

    pub fn sent(&mut self, destination: Transform, now: GameTime) -> i32 {
        let id = self.last_id.map_or(1, |id| {
            id.checked_add(1).filter(|id| *id != i32::MAX).unwrap_or(0)
        });
        self.last_id = Some(id);
        self.pending = Some(PendingTeleport {
            id,
            destination,
            sent_at: now,
            awaits_column: false,
        });
        self.synced_transform = destination;
        id
    }

    pub(crate) fn sent_with_column(&mut self, destination: Transform, now: GameTime) -> i32 {
        let id = self.sent(destination, now);
        if let Some(pending) = &mut self.pending {
            pending.awaits_column = true;
        }
        id
    }

    pub(crate) fn awaits_column(&self) -> bool {
        self.pending.is_some_and(|pending| pending.awaits_column)
    }

    pub fn resend_due(&self, now: GameTime) -> Option<Transform> {
        self.pending
            .filter(|pending| {
                !pending.awaits_column && now.0.saturating_sub(pending.sent_at.0) > RESEND_INTERVAL
            })
            .map(|pending| pending.destination)
    }

    pub(crate) fn accept(&mut self, id: i32, position: DVec3, look: Rotation) -> AcceptOutcome {
        let Some(pending) = self.pending else {
            return if self.last_id == Some(id) {
                AcceptOutcome::Invalid
            } else {
                AcceptOutcome::Ignored
            };
        };
        if pending.id != id {
            return AcceptOutcome::Ignored;
        }
        if position.distance(pending.destination.translation) < OFFSET_THRESHOLD {
            self.pending = None;
            self.synced_transform = pending.destination.with_rotation(look);
            AcceptOutcome::Confirmed
        } else {
            AcceptOutcome::Mismatch {
                destination: pending.destination,
            }
        }
    }

    pub fn diverged_from(&self, transform: Transform) -> Option<Transform> {
        (self.synced_transform != transform).then_some(self.synced_transform)
    }

    pub(crate) fn client_moved_to(&mut self, transform: Transform) {
        self.synced_transform = transform;
    }
}

#[must_use]
pub fn teleport_to(known: Transform, destination: Transform) -> Teleport {
    let mut relative = RelativeFlags::VELOCITY;
    let (yaw, pitch) = if destination.rotation == known.rotation {
        relative |= RelativeFlags::ROTATION;
        (0.0, 0.0)
    } else {
        (destination.rotation.yaw(), destination.rotation.pitch())
    };
    Teleport {
        position: destination.translation,
        velocity: DVec3::ZERO,
        yaw,
        pitch,
        relative,
    }
}

#[must_use]
pub fn landing(known: Transform, teleport: &Teleport) -> Transform {
    let mut body = BodyState {
        position: known.translation,
        ..BodyState::default()
    };
    let mut rotation = OrientationState::facing(known.rotation.yaw(), known.rotation.pitch());
    mcrs_minecraft_player_motion_state::apply_teleport(&mut body, &mut rotation, teleport);
    Transform {
        translation: body.position,
        rotation: Rotation::new(rotation.yaw, rotation.pitch),
    }
}

#[must_use]
pub fn position_packet(teleport_id: i32, teleport: &Teleport) -> ClientboundPlayerPosition {
    ClientboundPlayerPosition {
        teleport_id: VarInt(teleport_id),
        position: teleport.position,
        velocity: teleport.velocity,
        look: Look {
            yaw: teleport.yaw,
            pitch: teleport.pitch,
        },
        flags: teleport.relative,
    }
}

#[derive(SystemParam)]
pub(crate) struct ColumnLandings<'w, 's> {
    clients: Query<'w, 's, (&'static SentChunkView, Has<UnloadedClient>)>,
    landings: MessageWriter<'w, PlayerLanding>,
}

impl ColumnLandings<'_, '_> {
    pub(crate) fn misses_column(
        &self,
        player: Entity,
        sync: &TeleportSync,
        destination: Transform,
    ) -> bool {
        let column = ColumnPos::from(destination.translation);
        sync.awaits_column()
            || self.clients.get(player).is_ok_and(|(sent, is_loading)| {
                !is_loading && sent.0.is_some_and(|view| !view.reaches(column, 0))
            })
    }

    pub(crate) fn land_with_column(
        &mut self,
        session: PlayerSession,
        sync: &mut TeleportSync,
        destination: Transform,
        now: GameTime,
    ) {
        let teleport = Teleport {
            position: destination.translation,
            velocity: DVec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            relative: RelativeFlags::ROTATION,
        };
        let teleport_id = sync.sent_with_column(destination, now);
        self.landings.write(PlayerLanding {
            session,
            position: position_packet(teleport_id, &teleport),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64) -> Transform {
        Transform::default().with_translation(DVec3::new(x, 64.0, 0.0))
    }

    #[test]
    fn a_teleport_that_keeps_the_rotation_sends_it_relative_and_keeps_the_velocity() {
        let known = at(0.0).with_rotation(Rotation::new(720.0, 10.0));
        let destination = at(5.0).with_rotation(known.rotation);
        let packet = position_packet(7, &teleport_to(known, destination));
        let relative = RelativeFlags::ROTATION | RelativeFlags::VELOCITY;
        assert_eq!(
            (packet.teleport_id.0, packet.position, packet.velocity),
            (7, DVec3::new(5.0, 64.0, 0.0), DVec3::ZERO),
            "MVC-RSP-001: an absolute position"
        );
        assert_eq!(
            (packet.look.yaw, packet.look.pitch, packet.flags),
            (0.0, 0.0, relative),
            "MVC-RSP-001: yaw and pitch 0 with both rotation bits"
        );
    }

    #[test]
    fn a_turn_sends_the_raw_rotation_and_the_client_lands_on_the_server_transform() {
        let known = at(0.0);
        let destination = at(5.0).with_rotation(Rotation::new(720.0, -30.0));
        let teleport = teleport_to(known, destination);
        let packet = position_packet(1, &teleport);
        assert_eq!((packet.look.yaw, packet.look.pitch), (720.0, -30.0));
        assert!(!packet.flags.contains(RelativeFlags::YAW));
        assert_eq!(landing(known, &teleport), destination, "PHY-SRV-010");
    }

    #[test]
    fn the_first_teleport_has_id_1_and_each_later_one_the_next_id() {
        let mut state = TeleportSync::default();
        let ids = [
            state.sent(at(0.0), GameTime(0)),
            state.sent(at(1.0), GameTime(0)),
            state.sent(at(1.0), GameTime(0)),
        ];
        assert_eq!(ids, [1, 2, 3], "TP-CONFIRM-ID-001, TP-CONFIRM-ID-002");

        let mut state = TeleportSync {
            last_id: Some(i32::MAX - 2),
            ..TeleportSync::default()
        };
        let ids = [
            state.sent(at(0.0), GameTime(0)),
            state.sent(at(0.0), GameTime(0)),
        ];
        assert_eq!(ids, [i32::MAX - 1, 0], "TP-CONFIRM-ID-003");
    }

    #[test]
    fn only_an_accept_of_the_newest_id_at_the_destination_confirms() {
        let mut state = TeleportSync::default();
        let older = state.sent(at(0.0), GameTime(0));
        let newest = state.sent(at(10.0), GameTime(0));
        let destination = DVec3::new(10.0, 64.0, 0.0);
        let look = Rotation::new(0.0, 0.0);

        assert_eq!(
            state.accept(older, destination, look),
            AcceptOutcome::Ignored
        );
        assert_eq!(state.accept(99, destination, look), AcceptOutcome::Ignored);
        assert_eq!(
            state.accept(newest, destination + DVec3::X * 5.0, look),
            AcceptOutcome::Mismatch {
                destination: at(10.0)
            },
            "MVC-LAT-008: an accept away from the destination is a correction",
        );
        assert!(state.pending().is_some(), "TP-CONFIRM-ACC-002");
        assert_eq!(
            state.accept(newest, destination + DVec3::X * 0.0005, look),
            AcceptOutcome::Confirmed
        );
        assert!(state.pending().is_none());
        assert_eq!(
            state.accept(newest, destination, look),
            AcceptOutcome::Invalid,
            "TP-CONFIRM-ACC-005"
        );
        assert_eq!(
            state.accept(newest + 1000, destination, look),
            AcceptOutcome::Ignored,
            "TP-CONFIRM-ACC-006"
        );
    }

    #[test]
    fn a_move_resends_the_pending_teleport_once_more_than_20_ticks_passed() {
        let mut state = TeleportSync::default();
        state.sent(at(3.0), GameTime(100));
        assert_eq!(state.resend_due(GameTime(120)), None, "TP-CONFIRM-RES-006");
        assert_eq!(
            state.resend_due(GameTime(121)),
            Some(at(3.0)),
            "TP-CONFIRM-RES-002, TP-CONFIRM-RES-006"
        );
    }
}
