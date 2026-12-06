use bevy_app::{App, FixedUpdate, Last, Plugin};
use bevy_ecs::prelude::{on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_world::block_update::BlockPlaced;
use mcrs_minecraft_engine_world::owned_columns::OwnedColumns;
use mcrs_minecraft_engine_world::tick::TickSet;
use mcrs_minecraft_engine_world::world::lifecycle::ticket::{ColumnCoolSet, SectionEntitySet};
use mcrs_minecraft_engine_world::world::light_gate::ColumnLightSettled;
use mcrs_minecraft_engine_world::world::storage::chunk_spawn_set::ChunkSpawnSet;
use mcrs_minecraft_engine_world::world::storage::column::ColumnLifecycleSet;
use mcrs_minecraft_engine_world::world::storage::section_stage::SectionStageChanged;

use crate::advance_production::{advance_production, production_has_work};
use crate::answer_column_asks::{answer_column_asks, column_asks_pending};
use crate::cold_columns::{
    SaveRequest, ask_cold_column_ticks, ask_saved_column_ticks, columns_cooling,
    mark_changed_block_entities, mark_changed_sections, mark_final_light, save_all_loaded_columns,
    save_dirty_loaded_columns, write_cold_columns,
};
use crate::column_light::ColdStageLandSet;
use crate::column_production::ColumnProduction;
use crate::column_store::ColumnStoreLink;
use crate::column_streams::{ColumnStreamSet, land_viewed_columns, report_player_views};
use crate::column_ticks_answer::ColumnTicksAnswer;
use crate::column_ticks_ask::ColumnTicksAsk;
use crate::column_ticks_exchange::ColumnTicksExchange;
use crate::heightmap::update_column_heightmaps;
use crate::hot_ticket::{
    hot_tickets_stale, raise_hot_ticket, release_hot_ticket, track_hot_tickets,
};
use crate::stored_columns_landing::{
    PendingColumnFacts, attach_column_facts, column_facts_pending, fetch_loading_columns,
    land_stored_columns,
};

pub struct ColumnStorePlugin {
    owned: Option<OwnedColumns>,
}

impl ColumnStorePlugin {
    #[must_use]
    pub fn new(owned: Option<OwnedColumns>) -> Self {
        Self { owned }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StoredColumnLandSet;

impl Plugin for ColumnStorePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ColumnStoreLink::new(self.owned));
        app.init_resource::<ColumnProduction>();
        app.init_resource::<PendingColumnFacts>();
        app.add_message::<ColumnTicksAsk>();
        app.add_message::<ColumnTicksAnswer>();
        app.configure_sets(
            FixedUpdate,
            (
                ColumnTicksExchange::Ask,
                ColumnTicksExchange::Answer,
                ColumnTicksExchange::Use,
            )
                .chain()
                .in_set(ColumnCoolSet),
        );
        app.configure_sets(
            Last,
            (
                ColumnTicksExchange::Ask,
                ColumnTicksExchange::Answer,
                ColumnTicksExchange::Use,
            )
                .chain()
                .after(update_column_heightmaps),
        );
        app.configure_sets(
            FixedUpdate,
            ColdStageLandSet
                .in_set(TickSet::DomainInput)
                .after(StoredColumnLandSet),
        );
        app.add_observer(raise_hot_ticket);
        app.add_observer(release_hot_ticket);
        app.add_systems(
            FixedUpdate,
            (
                land_stored_columns
                    .in_set(TickSet::DomainInput)
                    .in_set(StoredColumnLandSet),
                (
                    mark_changed_sections.run_if(on_message::<BlockPlaced>),
                    mark_changed_block_entities,
                    ask_cold_column_ticks
                        .run_if(columns_cooling)
                        .in_set(ColumnTicksExchange::Ask),
                    write_cold_columns
                        .run_if(columns_cooling)
                        .in_set(ColumnTicksExchange::Use),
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
                track_hot_tickets
                    .run_if(hot_tickets_stale)
                    .in_set(TickSet::Project)
                    .after(ColumnLifecycleSet)
                    .before(ColumnStreamSet),
                advance_production
                    .run_if(production_has_work)
                    .in_set(ColumnStreamSet)
                    .after(report_player_views)
                    .before(land_viewed_columns),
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
                ask_saved_column_ticks
                    .run_if(resource_exists::<SaveRequest>)
                    .in_set(ColumnTicksExchange::Ask),
                (
                    save_dirty_loaded_columns.run_if(resource_exists::<SaveRequest>),
                    save_all_loaded_columns.run_if(resource_exists::<SaveRequest>),
                )
                    .chain()
                    .in_set(ColumnTicksExchange::Use),
            ),
        );
    }
}
