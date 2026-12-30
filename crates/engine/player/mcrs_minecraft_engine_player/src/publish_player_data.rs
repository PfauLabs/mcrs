use bevy_ecs::entity::{Entity, EntityHashSet};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Local, Query, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{EntryData, EntryView, PlayerEntryChanges};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{PlayerEnteredWorld, TileEvents};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_replication::{EntityDataRecord, EntryBytes, PlayerData, PlayerEntryReport};

use crate::player_entries::PlayerEntries;
use crate::replicated::Replicated;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublishPlayerEntries;

pub(crate) struct ShownPose;

impl EntryView for ShownPose {
    type Source = Pose;

    fn entry(pose: &Pose) -> EntryData {
        EntryData::Value(MetaDataValue::Pose(*pose))
    }

    fn default_entry() -> EntryData {
        Self::entry(&Pose::default())
    }
}

pub(crate) fn publish_player_data(
    players: Query<(Entity, &Owner, Option<&Replicated>), With<Player>>,
    mut entries: PlayerEntries,
    mut changes: ResMut<PlayerEntryChanges>,
    mut entered: MessageReader<PlayerEnteredWorld>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
    mut entered_now: Local<EntityHashSet>,
) {
    entered_now.clear();
    entered_now.extend(entered.read().map(|entry| entry.player));
    for (player, &Owner(session), _) in players.iter_many(&*entered_now).flatten() {
        if let Some(held) = entries.held_by_own_client(player) {
            send_own_data(&mut writer, session, &held);
        }
    }
    changes.take_by_entity(|player, changes| {
        let Ok((_, &Owner(session), replicated)) = players.get(player) else {
            return;
        };
        let Some(changed) = entries.changed(player, changes) else {
            return;
        };
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated)
            && let Some(held) = entries.held_by_viewers(player)
        {
            let report = PlayerEntryReport {
                changed: changed.for_viewers,
                held,
            };
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Reported(report).into()),
            );
        }
        if !entered_now.contains(&player) {
            send_own_data(&mut writer, session, &changed.for_own_client);
        }
    });
}

fn send_own_data(
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    session: PlayerSession,
    entries: &EntryBytes,
) {
    if let Some(packet) = EntityDataRecord::of(VarInt(player_network_id(session)), entries) {
        send_own_entity_state(writer, session, &packet, "player data");
    }
}
