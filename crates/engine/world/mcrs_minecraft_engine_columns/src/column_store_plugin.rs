use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Last, Plugin};
use bevy_ecs::prelude::{on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnCoolSet, ColumnLightSettled, OwnedColumns, SectionEntitySet,
};
use mcrs_minecraft_engine_section::{ChunkSpawnSet, ColumnLifecycleSet, SectionStageChanged};
use mcrs_minecraft_engine_tick::TickSet;

use crate::advance_production::{HeldColumns, advance_production, production_has_work};
use crate::answer_column_asks::{answer_column_asks, column_asks_pending};
use crate::cold_columns::{
    SaveRequest, columns_cooling, mark_changed_block_entities, mark_changed_sections,
    mark_final_light, report_cold_columns, save_all_loaded_columns, save_dirty_loaded_columns,
    write_cold_columns,
};
use crate::column_production::ColumnProduction;
use crate::column_store::ColumnStoreLink;
use crate::heightmap::update_column_heightmaps;
use crate::stored_columns_landing::{
    PendingColumnFacts, attach_column_facts, column_facts_pending, fetch_loading_columns,
    land_stored_columns,
};

pub struct ColumnStorePlugin<H> {
    owned: Option<OwnedColumns>,
    holder: PhantomData<fn() -> H>,
}

impl<H> ColumnStorePlugin<H> {
    #[must_use]
    pub fn new(owned: Option<OwnedColumns>) -> Self {
        Self {
            owned,
            holder: PhantomData,
        }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StoredColumnLandSet;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColumnSaveSet;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnStreamSet;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColdStageLandSet;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColumnProductionSet;

impl<H: HeldColumns> Plugin for ColumnStorePlugin<H> {
    fn build(&self, app: &mut App) {
        app.insert_resource(ColumnStoreLink::new(self.owned));
        app.init_resource::<ColumnProduction>();
        app.init_resource::<PendingColumnFacts>();
        app.configure_sets(FixedUpdate, ColumnSaveSet.in_set(ColumnCoolSet));
        app.configure_sets(Last, ColumnSaveSet.after(update_column_heightmaps));
        app.configure_sets(
            FixedUpdate,
            ColumnStreamSet
                .in_set(TickSet::Project)
                .after(ColumnLifecycleSet)
                .before(SectionEntitySet),
        );
        app.configure_sets(
            FixedUpdate,
            ColdStageLandSet
                .in_set(TickSet::DomainInput)
                .after(StoredColumnLandSet),
        );
        app.add_systems(
            FixedUpdate,
            (
                land_stored_columns
                    .in_set(TickSet::DomainInput)
                    .in_set(StoredColumnLandSet),
                (
                    mark_changed_sections.run_if(on_message::<BlockPlaced>),
                    mark_changed_block_entities,
                    report_cold_columns.run_if(columns_cooling),
                    write_cold_columns
                        .run_if(columns_cooling)
                        .in_set(ColumnSaveSet),
                )
                    .chain()
                    .in_set(ColumnCoolSet),
                fetch_loading_columns
                    .run_if(on_message::<SectionStageChanged>)
                    .in_set(ChunkSpawnSet)
                    .after(SectionEntitySet),
                attach_column_facts
                    .run_if(column_facts_pending)
                    .in_set(TickSet::Project)
                    .after(ColumnLifecycleSet)
                    .before(ColumnCoolSet)
                    .before(ColumnStreamSet),
                mark_final_light
                    .run_if(on_message::<ColumnLightSettled>)
                    .in_set(TickSet::Project)
                    .after(ColumnLifecycleSet)
                    .before(ColumnCoolSet),
                advance_production::<H>
                    .run_if(production_has_work)
                    .in_set(ColumnStreamSet)
                    .in_set(ColumnProductionSet),
            ),
        );
        if self.owned.is_some() {
            app.add_systems(
                Last,
                answer_column_asks
                    .run_if(column_asks_pending)
                    .after(update_column_heightmaps),
            );
        }
        app.add_systems(
            Last,
            (
                save_dirty_loaded_columns.run_if(resource_exists::<SaveRequest>),
                save_all_loaded_columns.run_if(resource_exists::<SaveRequest>),
            )
                .chain()
                .in_set(ColumnSaveSet),
        );
    }
}
