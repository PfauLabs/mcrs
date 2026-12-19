use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use mcrs_minecraft_engine_channel::HeldJoins;
use mcrs_minecraft_engine_column_lifecycle::{ColumnLoading, ColumnTicket};
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_player_flow::PersistedSnapshotExt;
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, InboundPlayerSpawn};

use crate::spawn_site::{SpawnColumns, SpawnSite};

pub(crate) fn holds_joins(held: Res<HeldJoins>) -> bool {
    !held.0.is_empty()
}

pub(crate) fn place_held_joins(
    mut held: ResMut<HeldJoins>,
    mut spawns: MessageWriter<InboundPlayerSpawn>,
    mut despawns: MessageReader<InboundPlayerDespawn>,
    mut tickets: Local<Option<SpawnColumns>>,
    loading: Query<(), With<ColumnLoading>>,
    mut column_tickets: MessageWriter<ColumnTicket>,
    store: Option<Res<ColumnStoreLink>>,
    site: SpawnSite,
) {
    for despawn in despawns.read() {
        held.0.retain(|spawn| spawn.session != despawn.session);
    }
    if !(store.is_some_and(|store| store.generates()) && site.join_reads_columns()) {
        spawns.write_batch(held.0.drain(..));
    } else if let Some(translation) = site.join_position() {
        for mut spawn in held.0.drain(..) {
            let [yaw, pitch] = spawn.snapshot.rotation().ok().flatten().unwrap_or_default();
            spawn.snapshot.insert_transform(Transform {
                translation,
                rotation: Rotation::new(yaw, pitch),
            });
            spawns.write(spawn);
        }
    }
    let wanted = (!held.0.is_empty()).then(|| site.join_columns());
    if *tickets != wanted && loading.single().is_ok() {
        if let Some(old) = *tickets {
            column_tickets.write_batch(old.columns().map(ColumnTicket::lower));
        }
        if let Some(new) = wanted {
            column_tickets.write_batch(new.columns().map(ColumnTicket::raise));
        }
        *tickets = wanted;
    }
}
