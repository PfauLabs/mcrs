use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerLoaded;
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};

use mcrs_minecraft_client_column::Columns;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_player::{LoadProgress, PlayerLoad};
use mcrs_minecraft_client_session::{LocalPlayer, LocalPlayerSpawned};

const TICK_ENDS_BEFORE_TIMEOUT: u8 = 60;

pub(crate) fn start_load(event: On<LocalPlayerSpawned>, mut player: Query<&mut PlayerLoad>) {
    if let Ok(mut load) = player.get_mut(event.entity) {
        load.set_if_neq(PlayerLoad::Loading(LoadProgress::default()));
    }
}

pub(crate) fn on_game_event(
    event: On<Received<ClientboundGameEvent>>,
    mut player: Query<&mut PlayerLoad, With<LocalPlayer>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if !matches!(packet.game_event, GameEventKind::LevelChunksLoadStart) {
        return;
    }
    let Ok(mut load) = player.single_mut() else {
        return;
    };
    if let PlayerLoad::Loading(progress) = &mut *load {
        progress.start_level_chunks();
    }
}

pub(crate) fn player_loading(player: Query<&PlayerLoad, With<LocalPlayer>>) -> bool {
    player
        .single()
        .is_ok_and(|load| matches!(load, PlayerLoad::Loading(_)))
}

pub(crate) fn end_player_load(
    player: Single<(&PhysicsTransform, &mut PlayerLoad), With<LocalPlayer>>,
    columns: Option<Res<ColumnStore>>,
    connection: Single<PlayConnection, With<JoinedGame>>,
) {
    let Some(mut connection) = connection.into_inner().writer() else {
        return;
    };
    let (transform, mut load) = player.into_inner();
    let PlayerLoad::Loading(progress) = *load else {
        return;
    };
    let ready = || {
        columns
            .as_deref()
            .is_some_and(|columns| level_ready(columns, transform.translation))
    };
    if progress.ready_to_end(ready) {
        connection.write_packet(&ServerboundPlayerLoaded);
        load.set_if_neq(PlayerLoad::Loaded);
    } else if progress.gave_up_waiting(TICK_ENDS_BEFORE_TIMEOUT) {
        load.set_if_neq(PlayerLoad::Loaded);
    }
}

fn level_ready(columns: &ColumnStore, position: DVec3) -> bool {
    columns.holds(ColumnPos::from(position)) || outside_height(columns, position)
}

fn outside_height(columns: &ColumnStore, position: DVec3) -> bool {
    columns.extent().is_some_and(|extent| {
        !extent.contains_section_y(BlockPos::from(position).y >> SectionPos::BITS)
    })
}
