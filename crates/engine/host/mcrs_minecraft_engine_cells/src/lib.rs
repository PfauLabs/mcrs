#![recursion_limit = "256"]

mod assign_global_entity_id;
mod autosave;
mod dim;
mod dim_cells;
mod dim_opening;
mod dim_tick;
mod dimension_stats;
mod entity_id_ranges;
mod own_players;
mod roster;
mod sub_app_builder;

pub use autosave::{
    AUTOSAVE_INTERVAL, AutosaveCadence, AutosavePlugin, advance_autosave_cadence, autosave_due,
};
pub use dim::{DimSubAppHandle, apply_dim_edits, drain_dim_despawn_queue, take_dim_outputs};
pub use dim_cells::{DimCells, DimCellsPlugin};
pub use dim_opening::{GenerationClaim, drain_dim_spawn_queue};
pub use dim_tick::{DimOutput, TickDimensions, TickDimensionsSet};
pub use dimension_stats::{DimensionLoad, DimensionStat, DimensionStats};
pub use roster::PlayerRoster;
pub use sub_app_builder::{ChunkRecordCompression, SynchronousChunkWrites};
