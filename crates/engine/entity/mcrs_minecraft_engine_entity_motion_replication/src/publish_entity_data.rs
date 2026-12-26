use bevy_ecs::query::{QueryBuilder, QueryData, With};
use bevy_ecs::system::{Query, Res, ResMut};
use bevy_ecs::world::FilteredEntityRef;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity_data::{EntryChanges, EntryTable};
use mcrs_minecraft_engine_entity_motion::Still;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape_codec::listed_value;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_replication::{MobReport, ReportedEntry};

use crate::PublishedTile;
use crate::assign_ids::Assigned;

pub(crate) fn read_entry_components<D: QueryData>(builder: &mut QueryBuilder<'_, D, With<Still>>) {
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
pub(crate) fn ids_assigned(assigned: Res<Assigned>) -> bool {
    !assigned.0.is_empty()
}

pub(crate) fn read_spawn_entries(
    entities: Query<(&EntityType, FilteredEntityRef), With<Still>>,
    table: Res<EntryTable>,
    mut assigned: ResMut<Assigned>,
    listed: ListedNames,
) {
    let names = listed.get();
    for release in &mut assigned.0 {
        if let Ok((&entity_type, entity)) = entities.get(release.subject.entity) {
            release.spawn_data = table.spawn_data(entity_type, &entity);
            release.entries = table.spawn_entries(entity_type, &entity);
            if let Some(names) = &names {
                list_entries(&mut release.entries, names);
            }
        }
    }
}

pub(crate) fn publish_entity_data(
    entities: Query<(&EntityType, &MotionId, &PublishedTile, FilteredEntityRef), With<Still>>,
    table: Res<EntryTable>,
    mut changes: ResMut<EntryChanges>,
    mut events: ResMut<TileEvents>,
    listed: ListedNames,
) {
    let names = listed.get();
    changes.take_by_entity(|entity, changes| {
        let Ok((&entity_type, id, published, entity)) = entities.get(entity) else {
            return;
        };
        let Some(tile) = published.tile() else {
            return;
        };
        let mut entries = table.changed_entries(entity_type, &entity, changes);
        if let Some(names) = &names {
            list_entries(&mut entries, names);
        }
        if !entries.is_empty() {
            events.push(
                tile,
                id.0,
                EntityEvent::Data(MobReport::Entries(entries).into()),
            );
        }
    });
}

fn list_entries(entries: &mut [ReportedEntry], names: &impl NameLookup) {
    for reported in entries {
        let text = match &mut reported.entry.value {
            MetaDataValue::Text(text) | MetaDataValue::OptionalText(Some(text)) => text,
            _ => continue,
        };
        if let Some(listed) = listed_value(text, names) {
            *text = listed;
        }
    }
}
