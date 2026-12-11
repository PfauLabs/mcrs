#![deny(clippy::arithmetic_side_effects)]

mod block_update_flags;
mod footprints;
mod precipitation;
mod random_pick;
mod random_tick_table;
mod scalar;
mod sequence;
mod spread;
mod stream;
mod ticking_positions;

pub use block_update_flags::BlockUpdateFlags;
pub use footprints::Footprints;
pub use precipitation::{
    PRECIPITATION_GATE, PRECIPITATION_TILE, PrecipitationHit, block_tile, precipitation_hits,
};
pub use random_pick::{RandomHit, RandomPick, RandomPicks, draw_random_picks};
pub use random_tick_table::{RandomTickTable, RandomTicks};
pub use scalar::{GameTick, ShardId};
pub use sequence::{SequenceClock, SubTick, TickKey};
pub use spread::{Serial, Spread};
pub use stream::{SectionStreams, StreamKey, StreamSeed};
pub use ticking_positions::{TickingPositions, TickingSectionMut};
