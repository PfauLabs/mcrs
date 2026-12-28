use bevy_app::App;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::entry_changes::{EntryChanges, PlayerEntryChanges};
use crate::entry_table::{Arrival, BitsSource, EntryTable, RowPart, ValueSource};
use crate::entry_value::{BitsValue, EntryValue, EntryView};

pub trait EntityDataAppExt {
    fn entity_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> EntityDataRows<'a>;
}

impl EntityDataAppExt for App {
    fn entity_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> EntityDataRows<'a> {
        self.init_resource::<EntryChanges>();
        self.init_resource::<PlayerEntryChanges>();
        EntityDataRows { app: self, kinds }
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
