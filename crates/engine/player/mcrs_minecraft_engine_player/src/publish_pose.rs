use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::{Changed, Or};
use bevy_ecs::system::{Populated, Query, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::Metadata;
use mcrs_minecraft_protocol_field::entity_data_index::{SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT};
use mcrs_minecraft_replication::{PlayerData, PlayerEntries};

use crate::replicated::Replicated;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::{
    ClientInfo, PlayerSprinting, ShiftKey, player_network_id,
};
use mcrs_minecraft_engine_shared::{PlayerEnteredWorld, TileEvents};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct OwnPoseEntries(Option<PlayerEntries>);

type PoseInputsChanged = Or<(
    Changed<Pose>,
    Changed<ShiftKey>,
    Changed<PlayerSprinting>,
    Changed<Health>,
    Changed<Air>,
    Changed<ClientInfo>,
    Changed<OwnPoseEntries>,
)>;

pub(crate) fn forget_own_pose_entries(
    mut entered: MessageReader<PlayerEnteredWorld>,
    mut players: Query<&mut OwnPoseEntries>,
) {
    for entered in entered.read() {
        if let Ok(mut own) = players.get_mut(entered.player) {
            own.set_if_neq(OwnPoseEntries::default());
        }
    }
}

pub(crate) fn publish_pose(
    mut players: Populated<
        (
            &Owner,
            &Pose,
            &ShiftKey,
            &PlayerSprinting,
            Option<&Health>,
            Option<&Air>,
            Option<&Dying>,
            Option<&ClientInfo>,
            &mut OwnPoseEntries,
            Option<&Replicated>,
        ),
        PoseInputsChanged,
    >,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
) {
    for (
        &Owner(session),
        &pose,
        &shift,
        &sprinting,
        health,
        air,
        dying,
        info,
        mut own,
        replicated,
    ) in &mut players
    {
        let entries = pose_entries(pose, shift, sprinting, health, air, dying, info);
        let changed = entries.changed_from(own.0.as_ref());
        if changed.is_empty() {
            continue;
        }
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated) {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Entries(entries).into()),
            );
        }
        own.set_if_neq(OwnPoseEntries(Some(entries)));
        let packet = ClientboundSetEntityData {
            entity_id: VarInt(player_network_id(session)),
            metadata: Metadata(changed),
        };
        send_own_entity_state(&mut writer, session, &packet, "pose entries");
    }
}

#[must_use]
pub(crate) fn pose_entries(
    pose: Pose,
    shift: ShiftKey,
    sprinting: PlayerSprinting,
    health: Option<&Health>,
    air: Option<&Air>,
    dying: Option<&Dying>,
    info: Option<&ClientInfo>,
) -> PlayerEntries {
    let mut entries = PlayerEntries {
        pose,
        air: air.copied().unwrap_or_default(),
        ..PlayerEntries::default()
    };
    if let Some(info) = info {
        entries.main_arm = info.main_arm;
        entries.skin_parts = info.displayed_skin_parts;
    }
    if shift.0 {
        entries.shared_flags |= SHARED_FLAG_SHIFT;
    }
    if sprinting.is_sprinting() {
        entries.shared_flags |= SHARED_FLAG_SPRINT;
    }
    if let Some(health) = health {
        entries.health = health.state().health;
        if dying.is_some_and(Dying::died) {
            entries.pose = Pose::Dying;
        }
    }
    entries
}
