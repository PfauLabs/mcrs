use bevy_ecs::query::{QueryBuilder, QueryData};
use bevy_ecs::system::{Query, Res, ResMut};
use bevy_ecs::world::FilteredEntityRef;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity_data::{EntryChanges, EntryTable};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_replication::MobReport;

use crate::PublishedTile;
use crate::assign_ids::Assigned;
use crate::mob_news::MobNews;

pub(crate) fn read_entry_components<D: QueryData>(builder: &mut QueryBuilder<'_, D>) {
    let components: Vec<_> = builder
        .world()
        .get_resource::<EntryTable>()
        .into_iter()
        .flat_map(EntryTable::components)
        .collect();
    builder.optional(|builder| {
        for component in components {
            builder.ref_id(component);
        }
    });
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn spawns_wait(assigned: Res<Assigned>, news: Res<MobNews>) -> bool {
    !assigned.0.is_empty() || !news.spawned.is_empty()
}

pub(crate) fn read_spawn_entries(
    entities: Query<(&EntityType, FilteredEntityRef)>,
    table: Res<EntryTable>,
    mut assigned: ResMut<Assigned>,
    mut news: ResMut<MobNews>,
) {
    for release in &mut assigned.0 {
        if let Ok((&entity_type, entity)) = entities.get(release.subject.entity) {
            release.spawn_data = table.spawn_data(entity_type, &entity);
            release.entries = table.spawn_entries(entity_type, &entity);
        }
    }
    for newborn in &mut news.spawned {
        if let Ok((&entity_type, entity)) = entities.get(newborn.entity) {
            newborn.entries = table.spawn_entries(entity_type, &entity);
        }
    }
}

pub(crate) fn publish_entity_data(
    entities: Query<(&EntityType, &MotionId, &PublishedTile, FilteredEntityRef)>,
    table: Res<EntryTable>,
    mut changes: ResMut<EntryChanges>,
    mut events: ResMut<TileEvents>,
) {
    changes.take_by_entity(|entity, changes| {
        let Ok((&entity_type, id, published, entity)) = entities.get(entity) else {
            return;
        };
        let Some(tile) = published.tile() else {
            return;
        };
        let entries = table.changed_entries(entity_type, &entity, changes);
        if !entries.is_empty() {
            events.push(
                tile,
                id.0,
                EntityEvent::Data(MobReport::Entries(entries).into()),
            );
        }
    });
}
