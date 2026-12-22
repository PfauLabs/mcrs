use bevy_app::App;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::entry_changes::EntryChanges;
use crate::entry_table::{Arrival, EntryRow, EntryTable, SpawnDataRow};
use crate::entry_value::{BitsValues, EntryValue, SpawnData};

pub trait EntityDataAppExt {
    fn entity_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> EntityDataRows<'a>;
}

impl EntityDataAppExt for App {
    fn entity_data<'a>(&'a mut self, kinds: &'a [EntityType]) -> EntityDataRows<'a> {
        self.init_resource::<EntryChanges>();
        EntityDataRows { app: self, kinds }
    }
}

pub struct EntityDataRows<'a> {
    app: &'a mut App,
    kinds: &'a [EntityType],
}

impl EntityDataRows<'_> {
    pub fn entry<C: EntryValue>(self, index: u8) -> Self {
        let row = EntryRow::entry::<C>(self.app.world_mut(), index, Arrival::Value);
        self.bind(row)
    }

    pub fn restart<C: EntryValue>(self, index: u8) -> Self {
        let row = EntryRow::entry::<C>(self.app.world_mut(), index, Arrival::Restart);
        self.bind(row)
    }

    pub fn bits<B: BitsValues>(self, index: u8) -> Self {
        let row = EntryRow::bits::<B>(self.app.world_mut(), index);
        self.bind(row)
    }

    pub fn spawn_data<C: SpawnData>(self) -> Self {
        let row = SpawnDataRow::of::<C>(self.app.world_mut());
        let mut table = self.app.world_mut().get_resource_or_init::<EntryTable>();
        for &kind in self.kinds {
            table.bind_spawn_data(kind, row);
        }
        self
    }

    fn bind(self, row: EntryRow) -> Self {
        let mut table = self.app.world_mut().get_resource_or_init::<EntryTable>();
        for &kind in self.kinds {
            table.bind(kind, row.clone());
        }
        self
    }
}
