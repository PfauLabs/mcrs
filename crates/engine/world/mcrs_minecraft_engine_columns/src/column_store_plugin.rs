use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Last, Plugin};
use bevy_ecs::lifecycle::{Discard, Insert};
use bevy_ecs::prelude::{on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnCoolSet, ColumnCoverage, ColumnLightSettled, ColumnTicketSet, SectionEntitySet,
};
use mcrs_minecraft_engine_section::{
    BlockEntity, ChunkSpawnSet, ColumnLifecycleSet, InSection, SectionStage, SectionStageChanged,
};
use mcrs_minecraft_engine_tick::TickSet;

use crate::advance_production::{HeldColumns, advance_production, production_has_work};
use crate::cold_columns::{
    SaveRequest, mark_block_entity, mark_changed_sections, mark_final_light, report_cold_columns,
    save_loaded_columns, write_cold_columns,
};
use crate::column_production::ColumnProduction;
use crate::column_store::ColumnStoreLink;
use crate::column_unproduced::ColumnUnproduced;
use crate::heightmap::update_column_heightmaps;
use crate::section_edits::SectionEdits;
use crate::stored_columns_landing::{
    LandingBudget, LandingPace, PendingColumnFacts, attach_column_facts, column_facts_pending,
    fetch_loading_columns, land_stored_columns, landing_clock_runs, landing_waits, measure_landing,
    read_retry_due, retry_unreadable_columns, start_landing_clock,
};

pub struct ColumnStorePlugin<H> {
    landing: LandingBudget,
    holder: PhantomData<fn() -> H>,
}

impl<H> Default for ColumnStorePlugin<H> {
    fn default() -> Self {
        Self {
            landing: LandingBudget::default(),
            holder: PhantomData,
        }
    }
}

impl<H> ColumnStorePlugin<H> {
    #[must_use]
    pub fn with_landing_budget(mut self, landing: LandingBudget) -> Self {
        self.landing = landing;
        self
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
        app.init_resource::<ColumnStoreLink>();
        app.init_resource::<ColumnProduction>();
        app.init_resource::<PendingColumnFacts>();
        app.add_message::<ColumnUnproduced>();
        app.add_message::<ColumnCoverage>();
        app.register_required_components::<SectionStage, SectionEdits>();
        app.insert_resource(LandingPace::new(self.landing));
        app.configure_sets(FixedUpdate, ColumnSaveSet.in_set(ColumnCoolSet));
        app.configure_sets(Last, ColumnSaveSet.after(update_column_heightmaps));
        app.configure_sets(
            FixedUpdate,
            ColumnStreamSet
                .in_set(TickSet::Project)
                .after(ColumnLifecycleSet)
                .after(ColumnTicketSet)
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
                start_landing_clock
                    .run_if(landing_waits)
                    .in_set(TickSet::DomainInput)
                    .in_set(StoredColumnLandSet)
                    .before(land_stored_columns),
                (
                    land_stored_columns,
                    retry_unreadable_columns.run_if(read_retry_due),
                )
                    .chain()
                    .in_set(TickSet::DomainInput)
                    .in_set(StoredColumnLandSet),
                measure_landing
                    .run_if(landing_clock_runs)
                    .in_set(TickSet::DomainInput)
                    .after(StoredColumnLandSet)
                    .before(ColdStageLandSet),
                (
                    mark_changed_sections.run_if(on_message::<BlockPlaced>),
                    report_cold_columns.run_if(on_message::<ColumnCoverage>),
                    write_cold_columns
                        .run_if(on_message::<ColumnCoverage>)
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
        app.add_systems(
            Last,
            save_loaded_columns
                .run_if(resource_exists::<SaveRequest>)
                .in_set(ColumnSaveSet),
        );
    }
}
