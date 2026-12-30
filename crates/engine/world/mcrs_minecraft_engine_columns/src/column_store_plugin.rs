use std::marker::PhantomData;

use bevy_app::{App, FixedFirst, FixedMainScheduleOrder, FixedUpdate, Last, Plugin};
use bevy_ecs::lifecycle::{Discard, Insert};
use bevy_ecs::prelude::{on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleLabel, SingleThreadedExecutor, SystemSet};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnCoolSet, ColumnCoverage, ColumnTicketSet, SectionEntitySet,
};
use mcrs_minecraft_engine_section::{
    BlockEntity, BlockEntityInSection, ColumnLifecycleSet, SectionStage, SectionStageChanged,
};
use mcrs_minecraft_engine_tick::TickSet;

use crate::advance_production::{HeldColumns, advance_production, production_has_work};
use crate::cold_columns::{
    SaveRequest, drop_replaced_kept_entries, mark_block_entity, mark_changed_sections,
    report_cold_columns, save_loaded_columns, write_cold_columns,
};
use crate::column_production::ColumnProduction;
use crate::column_store::ColumnStoreLink;
use crate::column_unproduced::ColumnUnproduced;
use crate::heightmap::update_column_heightmaps;
use crate::scheduled_ticks::ScheduledTicks;
use crate::section_edits::SectionEdits;
use crate::stored_columns_landing::{
    LandingPace, PendingColumnFacts, attach_column_facts, close_supply_pass, column_facts_pending,
    fetch_loading_columns, land_stored_columns, landing_waits, read_retry_due,
    retry_unreadable_columns, supply_is_open,
};

pub struct ColumnStorePlugin<H> {
    holder: PhantomData<fn() -> H>,
}

impl<H> Default for ColumnStorePlugin<H> {
    fn default() -> Self {
        Self {
            holder: PhantomData,
        }
    }
}

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnLanding;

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
        app.init_resource::<LandingPace>();
        app.init_resource::<ScheduledTicks>();
        app.add_observer(mark_block_entity::<Insert<(BlockEntityInSection, BlockEntity)>>);
        app.add_observer(mark_block_entity::<Discard<(BlockEntityInSection, BlockEntity)>>);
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
        app.configure_sets(FixedUpdate, ColdStageLandSet.in_set(TickSet::DomainInput));
        app.init_schedule(ColumnLanding);
        app.edit_schedule(ColumnLanding, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
        app.add_systems(ColumnLanding, land_stored_columns.run_if(landing_waits));
        if let Some(mut order) = app.world_mut().get_resource_mut::<FixedMainScheduleOrder>() {
            order.insert_before(FixedFirst, ColumnLanding);
        }
        app.add_systems(
            FixedUpdate,
            (
                (
                    close_supply_pass.run_if(supply_is_open),
                    retry_unreadable_columns.run_if(read_retry_due),
                )
                    .chain()
                    .in_set(TickSet::DomainInput)
                    .before(ColdStageLandSet),
                (
                    mark_changed_sections.run_if(on_message::<BlockPlaced>),
                    drop_replaced_kept_entries.run_if(on_message::<BlockPlaced>),
                    drop_replaced_kept_entries.run_if(on_message::<BlockPlaced>),
                    report_cold_columns.run_if(on_message::<ColumnCoverage>),
                    write_cold_columns
                        .run_if(on_message::<ColumnCoverage>)
                        .in_set(ColumnSaveSet),
                )
                    .chain_ignore_deferred()
                    .in_set(ColumnCoolSet),
                fetch_loading_columns
                    .run_if(on_message::<SectionStageChanged>)
                    .after(TickSet::Project)
                    .before(TickSet::Output),
                attach_column_facts
                    .run_if(column_facts_pending)
                    .in_set(TickSet::Project)
                    .after(ColumnLifecycleSet)
                    .before(ColumnCoolSet)
                    .before(ColumnStreamSet),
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
