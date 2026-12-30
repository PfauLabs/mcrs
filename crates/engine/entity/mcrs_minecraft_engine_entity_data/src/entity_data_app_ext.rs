use bevy_app::App;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::entry_table::{Arrival, BitsSource, EntryTable, RowPart, ValueSource};
use crate::entry_value::{BitsValue, EntryValue, EntryView};
use crate::received_data::{ReadEntry, ReceivedData};

pub trait EntityDataAppExt {
    fn entity_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> EntityDataRows<'a>;

    fn received_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> ReceivedDataRows<'a>;
}

impl EntityDataAppExt for App {
    fn entity_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> EntityDataRows<'a> {
        EntityDataRows { app: self, kinds }
    }

    fn received_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> ReceivedDataRows<'a> {
        ReceivedDataRows { app: self, kinds }
    }
}

pub struct EntityDataRows<'a> {
    app: &'a mut App,
    kinds: &'a [EntityType],
}

impl EntityDataRows<'_> {
    pub fn entry<V: EntryView>(self, index: u8) -> Self {
        let source = ValueSource::of::<V>(self.app.world_mut(), Arrival::Value);
        self.bind(index, RowPart::Value(source))
    }

    pub fn over<V: EntryView>(self, index: u8) -> Self {
        let source = ValueSource::of::<V>(self.app.world_mut(), Arrival::Value);
        self.bind(index, RowPart::Over(source))
    }

    pub fn bit<B: BitsValue>(self, index: u8) -> Self {
        let source = BitsSource::of::<B>(self.app.world_mut());
        self.bind(index, RowPart::Bits(source))
    }

    pub(crate) fn restart<C: EntryValue>(self, index: u8) -> Self {
        let source = ValueSource::of::<C>(self.app.world_mut(), Arrival::Restart);
        self.bind(index, RowPart::Value(source))
    }

    pub(crate) fn spawn_data_from(self, index: u8) -> Self {
        let mut table = self.app.world_mut().get_resource_or_init::<EntryTable>();
        for &kind in self.kinds {
            table.bind_spawn_data(kind, index);
        }
        self
    }

    fn bind(self, index: u8, part: RowPart) -> Self {
        let mut table = self.app.world_mut().get_resource_or_init::<EntryTable>();
        for &kind in self.kinds {
            table.bind(kind, index, part);
        }
        self
    }
}

pub struct ReceivedDataRows<'a> {
    app: &'a mut App,
    kinds: &'a [EntityType],
}

impl ReceivedDataRows<'_> {
    pub fn entry(self, index: u8, read: ReadEntry) -> Self {
        let mut table = self.app.world_mut().get_resource_or_init::<ReceivedData>();
        for &kind in self.kinds {
            table.bind(kind, index, read);
        }
        self
    }
}
