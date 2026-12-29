use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use bevy_ecs::world::FilteredEntityRef;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{EntryData, EntryTable, EntryView, PlayerEntryChanges};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{PlayerEnteredWorld, TileEvents};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::{Encode, VarInt};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;
use mcrs_minecraft_replication::{
    EntityDataRecord, EntryBytes, PlayerData, PlayerEntryReport, ReportedEntry,
};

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
    players: Query<(&Owner, Option<&Replicated>, FilteredEntityRef), With<Player>>,
    table: Res<EntryTable>,
    mut changes: ResMut<PlayerEntryChanges>,
    mut entries: MessageReader<PlayerEnteredWorld>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut events: Option<ResMut<TileEvents>>,
    listed: ListedNames,
    mut entered: Local<EntityHashSet>,
    mut scratch: Local<Vec<u8>>,
    mut changed: Local<Vec<u8>>,
    mut own: Local<Vec<u8>>,
) {
    let names = listed.get();
    entered.clear();
    entered.extend(entries.read().map(|entry| entry.player));
    for (&Owner(session), _, entity) in players.iter_many(&*entered).flatten() {
        own.clear();
        for reported in table
            .held_entries(EntityType::Player, &entity, &names, &mut scratch)
            .filter(own_client_reads)
        {
            append(&mut own, &reported);
        }
        send_own_data(&mut writer, session, &own);
    }
    changes.take_by_entity(|player, changes| {
        let Ok((&Owner(session), replicated, entity)) = players.get(player) else {
            return;
        };
        own.clear();
        changed.clear();
        for reported in
            table.changed_entries(EntityType::Player, &entity, changes, &names, &mut scratch)
        {
            append(&mut changed, &reported);
            if own_client_reads(&reported) {
                append(&mut own, &reported);
            }
        }
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated) {
            let report = PlayerEntryReport {
                changed: EntryBytes::copy_of(changed.as_slice()),
                held: held_by_viewers(&table, &entity, &listed, &mut scratch, &mut changed),
            };
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Reported(report).into()),
            );
        }
        if !entered.contains(&player) {
            send_own_data(&mut writer, session, &own);
        }
    });
}

pub(crate) fn held_by_viewers(
    table: &EntryTable,
    player: &FilteredEntityRef<'_, '_>,
    listed: &ListedNames,
    scratch: &mut Vec<u8>,
    bytes: &mut Vec<u8>,
) -> EntryBytes {
    let names = listed.get();
    bytes.clear();
    for reported in table
        .held_entries(EntityType::Player, player, &names, scratch)
        .filter(|reported| !reported.at_default)
    {
        append(bytes, &reported);
    }
    EntryBytes::copy_of(bytes.as_slice())
}

fn own_client_reads(reported: &ReportedEntry) -> bool {
    reported.entry.index != POSE
}

fn append(bytes: &mut Vec<u8>, reported: &ReportedEntry) {
    let start = bytes.len();
    if let Err(error) = reported.entry.encode(&mut *bytes) {
        bytes.truncate(start);
        tracing::warn!(
            index = reported.entry.index,
            "an entity value of a player did not encode: {error}"
        );
    }
}

fn send_own_data(
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    session: PlayerSession,
    entries: &[u8],
) {
    let entries = EntryBytes::copy_of(entries);
    if let Some(packet) = EntityDataRecord::of(VarInt(player_network_id(session)), &entries) {
        send_own_entity_state(writer, session, &packet, "player data");
    }
}
