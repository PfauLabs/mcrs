use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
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
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::POSE;
use mcrs_minecraft_replication::{
    EntityDataRecord, EntryBytes, PlayerData, PlayerEntryReport, ReportedEntry,
};

use crate::replicated::Replicated;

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
) {
    let names = listed.get();
    entered.clear();
    entered.extend(entries.read().map(|entry| entry.player));
    for (&Owner(session), _, entity) in players.iter_many(&*entered).flatten() {
        let held = table.held_entries(EntityType::Player, &entity, &names, &mut scratch);
        send_own_data(
            &mut writer,
            session,
            &encoded(held.filter(own_client_reads)),
        );
    }
    changes.take_by_entity(|player, changes| {
        let Ok((&Owner(session), replicated, entity)) = players.get(player) else {
            return;
        };
        let mut own = EntryBytes::default();
        let mut changed = EntryBytes::default();
        for reported in
            table.changed_entries(EntityType::Player, &entity, changes, &names, &mut scratch)
        {
            push(&mut changed, &reported);
            if own_client_reads(&reported) {
                push(&mut own, &reported);
            }
        }
        if let (Some(events), Some(replicated)) = (events.as_deref_mut(), replicated) {
            let held = held_by_viewers(&table, &entity, &listed, &mut scratch);
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Reported(PlayerEntryReport { changed, held }).into()),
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
) -> EntryBytes {
    let names = listed.get();
    encoded(
        table
            .held_entries(EntityType::Player, player, &names, scratch)
            .filter(|reported| !reported.at_default),
    )
}

fn own_client_reads(reported: &ReportedEntry) -> bool {
    reported.entry.index != POSE
}

fn encoded(entries: impl Iterator<Item = ReportedEntry>) -> EntryBytes {
    let mut bytes = EntryBytes::default();
    for reported in entries {
        push(&mut bytes, &reported);
    }
    bytes
}

fn push(bytes: &mut EntryBytes, reported: &ReportedEntry) {
    if let Err(error) = bytes.push(&reported.entry) {
        tracing::warn!(
            index = reported.entry.index,
            "an entity value of a player did not encode: {error}"
        );
    }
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
