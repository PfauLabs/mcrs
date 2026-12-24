use bevy_ecs::component::ComponentId;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{FilteredEntityRef, World};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_numeric::{Inserted, OnEqual, SortKey, SortedVec};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_replication::{EntryState, ReportedEntry};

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

#[derive(Debug)]
struct ByIndex;

impl SortKey<'_, EntryRow> for ByIndex {
    type Key = u8;

    fn key(row: &EntryRow) -> u8 {
        row.index
    }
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

    fn report(&self, value: MetaDataValue<'static>, state: EntryState) -> ReportedEntry {
        ReportedEntry {
            entry: MetadataEntry {
                index: self.index,
                value,
            },
            state,
            restart: self.arrival == Arrival::Restart,
        }
    }

    fn present(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<ReportedEntry> {
        let value = (self.read)(entity)?;
        let state = if value == (self.default)() {
            EntryState::Default
        } else {
            EntryState::Set
        };
        Some(self.report(value, state))
    }

    fn after_change(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<ReportedEntry> {
        self.present(entity).or_else(|| {
            (self.arrival == Arrival::Value)
                .then(|| self.report((self.default)(), EntryState::Removed))
        })
    }
}

fn integer(value: &MetaDataValue<'_>) -> Option<i32> {
    match value {
        MetaDataValue::Direction(direction) => Some(*direction as i32),
        MetaDataValue::VarInt(value) => Some(value.0),
        MetaDataValue::BlockState(state) => Some(i32::from(state.0)),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct KindRows {
    entries: SortedVec<EntryRow, ByIndex>,
    spawn_data: Option<u8>,
}

impl KindRows {
    fn row(&self, index: u8) -> Option<&EntryRow> {
        self.entries.iter().find(|row| row.index == index)
    }
}

#[derive(Resource, Debug, Default)]
pub struct EntryTable {
    kinds: Vec<KindRows>,
}

impl EntryTable {
    pub(crate) fn bind(&mut self, entity_type: EntityType, row: EntryRow) {
        let Some(KindRows { entries: rows, .. }) = self.kind_mut(entity_type) else {
            return;
        };
        let index = row.index;
        if let Inserted::Replaced(_) = rows.insert(row, OnEqual::Replace) {
            tracing::warn!(
                ?entity_type,
                index,
                "a second row for one entry of a kind replaces the first row"
            );
        }
    }

    pub(crate) fn bind_spawn_data(&mut self, entity_type: EntityType, index: u8) {
        let Some(kind) = self.kind_mut(entity_type) else {
            return;
        };
        if kind
            .row(index)
            .and_then(|row| integer(&(row.default)()))
            .is_none()
        {
            tracing::warn!(
                ?entity_type,
                index,
                "the spawn data needs an earlier row with an integer value and is 0 without one"
            );
        }
        if kind.spawn_data.replace(index).is_some() {
            tracing::warn!(
                ?entity_type,
                "a second row for the spawn data of a kind replaces the first row"
            );
        }
    }

    pub fn components(&self) -> impl Iterator<Item = ComponentId> {
        self.kinds
            .iter()
            .flat_map(|kind| &kind.entries)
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
            .filter_map(|row| row.present(entity))
            .collect()
    }

    #[must_use]
    pub fn spawn_data(
        &self,
        entity_type: EntityType,
        entity: &FilteredEntityRef<'_, '_>,
    ) -> Option<i32> {
        let kind = self.kinds.get(entity_type.id().index())?;
        let index = kind.spawn_data?;
        let value = kind
            .row(index)
            .and_then(|row| integer(&(row.read)(entity).unwrap_or_else(|| (row.default)())));
        Some(value.unwrap_or(0))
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

    fn kind_mut(&mut self, entity_type: EntityType) -> Option<&mut KindRows> {
        let at = entity_type.id().index();
        if self.kinds.len() <= at {
            self.kinds.resize_with(at + 1, KindRows::default);
        }
        self.kinds.get_mut(at)
    }

    fn rows_of(&self, entity_type: EntityType) -> &[EntryRow] {
        self.kinds
            .get(entity_type.id().index())
            .map_or(&[], |kind| &kind.entries)
    }
}
