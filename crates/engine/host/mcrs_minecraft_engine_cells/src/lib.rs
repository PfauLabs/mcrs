#![recursion_limit = "256"]

mod assign_global_entity_id;
mod autosave;
mod cell_mail;
mod chunk_record_compression;
mod dim;
mod dim_cells;
mod dim_tick;
mod entity_id_ranges;
mod generation_claim;
mod join;
mod own_players;
mod roster;
mod sub_app_builder;
mod synchronous_chunk_writes;

pub use autosave::{
    AUTOSAVE_INTERVAL, AutosaveCadence, AutosavePlugin, advance_autosave_cadence, autosave_due,
};
pub use chunk_record_compression::ChunkRecordCompression;
pub use dim::{DimSubAppHandle, drain_dim_despawn_queue, take_dim_outputs};
pub use dim_cells::{DimCells, DimCellsPlugin};
pub use dim_tick::{TickDimensions, TickDimensionsSet};
pub use generation_claim::GenerationClaim;
pub use join::place_joining_players;
pub use roster::PlayerRoster;
pub use sub_app_builder::drain_dim_spawn_queue;
pub use synchronous_chunk_writes::SynchronousChunkWrites;
