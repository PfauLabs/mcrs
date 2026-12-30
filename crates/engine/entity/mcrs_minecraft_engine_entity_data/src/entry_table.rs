use bevy_ecs::component::ComponentId;
use bevy_ecs::query::{QueryBuilder, QueryData, QueryFilter};
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{FilteredEntityRef, World};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_replication::ReportedEntry;

use crate::entry_changes::{EntryChange, queue_changes};
use crate::entry_value::{BitsValue, EntryData, EntryView, byte};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrival {
    Value,
    Restart,
}

type Read<T> = fn(&FilteredEntityRef<'_, '_>) -> Option<T>;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ValueSource {
    component: ComponentId,
    arrival: Arrival,
    read: Read<EntryData>,
    default: fn() -> EntryData,
}

impl ValueSource {
    pub(crate) fn of<V: EntryView>(world: &mut World, arrival: Arrival) -> Self {
        Self {
            component: queue_changes::<V::Source>(world),
            arrival,
            read: |entity| entity.get::<V::Source>().map(V::entry),
            default: V::default_entry,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BitsSource {
    component: ComponentId,
    read: Read<u8>,
    default: u8,
}

impl BitsSource {
    pub(crate) fn of<B: BitsValue>(world: &mut World) -> Self {
        Self {
            component: queue_changes::<B>(world),
            read: |entity| entity.get::<B>().map(B::bits),
            default: B::default().bits(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RowPart {
    Value(ValueSource),
    Over(ValueSource),
    Bits(BitsSource),
}

#[derive(Debug)]
struct EntryRow {
    index: u8,
    over: Option<ValueSource>,
    value: Option<ValueSource>,
    bits: Vec<BitsSource>,
}

#[derive(Debug)]
struct ByIndex;

impl SortKey<'_, EntryRow> for ByIndex {
    type Key = u8;

    fn key(row: &EntryRow) -> u8 {
        row.index
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
enum Joined {
    Added,
    Replaced,
}

impl EntryRow {
    const fn new(index: u8) -> Self {
        Self {
            index,
            over: None,
            value: None,
            bits: Vec::new(),
        }
    }

    fn join(&mut self, part: RowPart) -> Joined {
        let replaced = match part {
            RowPart::Value(source) => {
                let bits = !self.bits.is_empty();
                self.bits.clear();
                self.value.replace(source).is_some() || bits
            }
            RowPart::Over(source) => self.over.replace(source).is_some(),
            RowPart::Bits(source) => {
                self.bits.retain(|bits| bits.component != source.component);
                self.bits.push(source);
                self.value.take().is_some()
            }
        };
        if replaced {
            Joined::Replaced
        } else {
            Joined::Added
        }
    }

    fn components(&self) -> impl Iterator<Item = ComponentId> {
        let values = self.over.iter().chain(&self.value);
        values
            .map(|source| source.component)
            .chain(self.bits.iter().map(|source| source.component))
    }

    fn restarts(&self) -> bool {
        self.value
            .is_some_and(|source| source.arrival == Arrival::Restart)
    }

    fn read(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<EntryData> {
        let read = |source: ValueSource| (source.read)(entity);
        self.over
            .and_then(read)
            .or_else(|| self.value.and_then(read))
            .or_else(|| self.read_bits(entity))
    }

    fn read_bits(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<EntryData> {
        let held = |source: &BitsSource| (source.read)(entity);
        self.bits.iter().find_map(held)?;
        Some(bits_of(&self.bits, |source| {
            held(source).unwrap_or(source.default)
        }))
    }

    fn default_data(&self) -> EntryData {
        self.value.or(self.over).map_or_else(
            || bits_of(&self.bits, |source| source.default),
            |source| (source.default)(),
        )
    }

    fn report<L: NameIds + IdNames>(
        &self,
        data: EntryData,
        names: &L,
        scratch: &mut Vec<u8>,
    ) -> Option<ReportedEntry> {
        let at_default = data == self.default_data();
        let value = data
            .on_wire(names, scratch)
            .inspect_err(|error| {
                tracing::warn!(
                    index = self.index,
                    "an entity value did not encode: {error}"
                );
            })
            .ok()?;
        Some(ReportedEntry {
            entry: MetadataEntry {
                index: self.index,
                value,
            },
            restart: self.restarts(),
            at_default,
        })
    }

    fn after_change(&self, entity: &FilteredEntityRef<'_, '_>) -> Option<EntryData> {
        self.read(entity)
            .or_else(|| (!self.restarts()).then(|| self.default_data()))
    }
}

fn bits_of(sources: &[BitsSource], bits: impl Fn(&BitsSource) -> u8) -> EntryData {
    EntryData::Value(byte(
        sources
            .iter()
            .fold(0, |merged, source| merged | bits(source)),
    ))
}

fn integer(data: &EntryData) -> Option<i32> {
    let EntryData::Value(value) = data else {
        return None;
    };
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

#[derive(Clone, Copy, Debug)]
pub enum EntryKinds {
    Every,
    Only(EntityType),
}

#[derive(Resource, Debug, Default)]
pub struct EntryTable {
    kinds: Vec<KindRows>,
}

impl EntryTable {
    pub(crate) fn bind(&mut self, entity_type: EntityType, index: u8, part: RowPart) {
        let Some(KindRows { entries: rows, .. }) = self.kind_mut(entity_type) else {
            return;
        };
        let mut row = rows.remove(&index).unwrap_or_else(|| EntryRow::new(index));
        if row.join(part) == Joined::Replaced {
            tracing::warn!(
                ?entity_type,
                index,
                "a second source for one entry of a kind replaces the first source"
            );
        }
        rows.insert(row, OnEqual::Replace);
    }

    pub(crate) fn bind_spawn_data(&mut self, entity_type: EntityType, index: u8) {
        let Some(kind) = self.kind_mut(entity_type) else {
            return;
        };
        if kind
            .row(index)
            .and_then(|row| integer(&row.default_data()))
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

    fn components_of(&self, kinds: EntryKinds) -> impl Iterator<Item = ComponentId> {
        let kinds = match kinds {
            EntryKinds::Only(entity_type) => self
                .kinds
                .get(entity_type.id().index())
                .map_or(&[][..], std::slice::from_ref),
            EntryKinds::Every => &self.kinds,
        };
        kinds
            .iter()
            .flat_map(|kind| &kind.entries)
            .flat_map(EntryRow::components)
    }

    #[must_use]
    pub fn spawn_entries<L: NameIds + IdNames>(
        &self,
        entity_type: EntityType,
        entity: &FilteredEntityRef<'_, '_>,
        names: &L,
        scratch: &mut Vec<u8>,
    ) -> Vec<ReportedEntry> {
        self.held_entries(entity_type, entity, names, scratch)
            .filter(|reported| !reported.at_default)
            .collect()
    }

    pub fn held_entries<L: NameIds + IdNames>(
        &self,
        entity_type: EntityType,
        entity: &FilteredEntityRef<'_, '_>,
        names: &L,
        scratch: &mut Vec<u8>,
    ) -> impl Iterator<Item = ReportedEntry> {
        self.rows_of(entity_type)
            .iter()
            .filter_map(|row| row.report(row.read(entity)?, names, scratch))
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
            .and_then(|row| integer(&row.read(entity).unwrap_or_else(|| row.default_data())));
        Some(value.unwrap_or(0))
    }

    pub fn changed_entries<L: NameIds + IdNames>(
        &self,
        entity_type: EntityType,
        entity: &FilteredEntityRef<'_, '_>,
        changes: &[EntryChange],
        names: &L,
        scratch: &mut Vec<u8>,
    ) -> impl Iterator<Item = ReportedEntry> {
        self.rows_of(entity_type)
            .iter()
            .filter(|row| {
                row.components()
                    .any(|component| changes.iter().any(|change| change.component == component))
            })
            .filter_map(|row| row.report(row.after_change(entity)?, names, scratch))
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

pub fn read_entries_of<D: QueryData, F: QueryFilter>(
    kinds: EntryKinds,
) -> impl FnOnce(&mut QueryBuilder<'_, D, F>) {
    move |builder| {
        let components: Vec<_> = builder
            .world()
            .get_resource::<EntryTable>()
            .into_iter()
            .flat_map(|table| table.components_of(kinds))
            .collect();
        builder.optional(|builder| {
            for component in components {
                builder.ref_id(component);
            }
        });
    }
}
