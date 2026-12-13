#![recursion_limit = "256"]

mod assign_global_entity_id;
mod autosave;
mod cell_mail;
mod dim;
mod dim_cells;
mod dim_tick;
mod entity_id_ranges;
mod join;
mod own_players;
mod roster;
mod sub_app_builder;

pub use autosave::{
    AUTOSAVE_INTERVAL, AutosaveCadence, AutosavePlugin, advance_autosave_cadence, autosave_due,
};
pub use dim::{DimSubAppHandle, drain_dim_despawn_queue, take_dim_outputs};
pub use dim_cells::{DimCells, DimCellsPlugin};
pub use dim_tick::{TickDimensions, TickDimensionsSet};
pub use join::place_joining_players;
pub use roster::PlayerRoster;
pub use sub_app_builder::{
    ChunkRecordCompression, GenerationClaim, SynchronousChunkWrites, drain_dim_spawn_queue,
};
