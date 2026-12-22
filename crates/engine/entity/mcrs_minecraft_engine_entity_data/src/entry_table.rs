use bevy_ecs::component::ComponentId;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{FilteredEntityRef, World};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_replication::ReportedEntry;

use crate::entry_changes::{EntryChange, queue_changes};
use crate::entry_value::{BitsValues, EntryValue, byte};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrival {
    Value,
    Restart,
}

#[derive(Clone, Debug)]
pub(crate) struct EntryRow {
    index: u8,
    arrival: Arrival,
    components: Vec<ComponentId>,
    read: fn(&FilteredEntityRef<'_, '_>) -> Option<MetaDataValue<'static>>,
    default: fn() -> MetaDataValue<'static>,
}

impl EntryRow {
    pub(crate) fn entry<C: EntryValue>(world: &mut World, index: u8, arrival: Arrival) -> Self {
        Self {
            index,
            arrival,
            components: vec![queue_changes::<C>(world)],
            read: |entity| entity.get::<C>().map(C::entry),
            default: || C::default().entry(),
        }
    }

    pub(crate) fn bits<B: BitsValues>(world: &mut World, index: u8) -> Self {
        Self {
            index,
            arrival: Arrival::Value,
            components: B::register(world),
            read: |entity| B::read(entity).map(byte),
            default: || byte(B::default_bits()),
        }
    }

    fn report(&self, value: MetaDataValue<'static>) -> ReportedEntry {
        ReportedEntry {
            entry: MetadataEntry {
                index: self.index,
                value,
            },
            restart: self.arrival == Arrival::Restart,
        }
    }

    fn at_spawn(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<ReportedEntry> {
        (self.read)(entity)
            .filter(|value| *value != (self.default)())
            .map(|value| self.report(value))
    }

    fn after_change(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<ReportedEntry> {
        match ((self.read)(entity), self.arrival) {
            (Some(value), _) => Some(self.report(value)),
            (None, Arrival::Value) => Some(self.report((self.default)())),
            (None, Arrival::Restart) => None,
        }
    }
}

#[derive(Resource, Debug, Default)]
pub struct EntryTable {
    rows: Vec<Vec<EntryRow>>,
}

impl EntryTable {
    pub(crate) fn bind(&mut self, entity_type: EntityType, row: EntryRow) {
        let at = entity_type.id().index();
        if self.rows.len() <= at {
            self.rows.resize_with(at + 1, Vec::new);
        }
        let Some(rows) = self.rows.get_mut(at) else {
            return;
        };
        match rows.binary_search_by_key(&row.index, |row| row.index) {
            Ok(taken) => {
                tracing::warn!(
                    ?entity_type,
                    index = row.index,
                    "a second row for one entry of a kind replaces the first row"
                );
                if let Some(old) = rows.get_mut(taken) {
                    *old = row;
                }
            }
            Err(free) => rows.insert(free, row),
        }
    }

    pub fn components(&self) -> impl Iterator<Item = ComponentId> {
        self.rows
            .iter()
            .flatten()
            .flat_map(|row| row.components.iter().copied())
    }

    #[must_use]
    pub fn spawn_entries(
        &self,
        entity_type: EntityType,
        entity: &FilteredEntityRef<'_, '_>,
    ) -> Vec<ReportedEntry> {
        self.rows_of(entity_type)
            .iter()
            .filter_map(|row| row.at_spawn(entity))
            .collect()
    }

    #[must_use]
    pub fn changed_entries(
        &self,
        entity_type: EntityType,
        entity: &FilteredEntityRef<'_, '_>,
        changes: &[EntryChange],
    ) -> Vec<ReportedEntry> {
        self.rows_of(entity_type)
            .iter()
            .filter(|row| {
                changes
                    .iter()
                    .any(|change| row.components.contains(&change.component))
            })
            .filter_map(|row| row.after_change(entity))
            .collect()
    }

    fn rows_of(&self, entity_type: EntityType) -> &[EntryRow] {
        self.rows
            .get(entity_type.id().index())
            .map_or(&[], Vec::as_slice)
    }
}
