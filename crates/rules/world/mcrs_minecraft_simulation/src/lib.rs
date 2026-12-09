#![deny(clippy::arithmetic_side_effects)]

mod access;
mod behaviour;
mod chain;
mod cx;
mod cx_update;
mod event_queue;
mod footprints;
mod message;
mod output;
mod overlay;
mod policy;
mod precipitation;
mod random_pick;
mod random_step;
mod random_tick_table;
mod region;
mod scalar;
mod section;
mod sequence;
mod shard;
mod step;
mod step_blocks;
mod step_schedule;
mod step_updates;
mod step_writes;
mod stream;
mod tick_queue;
mod ticking_positions;
mod tile_task;

pub use access::{PartitionKind, SectionProperties, SimulatedSections, SimulationVolume};
pub use behaviour::{BlockBehaviour, BlockFacts};
pub use chain::ChainLimit;
pub use event_queue::{BlockEvent, DrainEnd, Drained, EventQueue, QueuedEvent};
pub use footprints::Footprints;
pub use message::{ChainOrigin, Message, MessageBody, UpdateRequest};
pub use output::{BlockWrite, ChainLedger, Destroyed, StepError, StepOutput, StepReport};
pub use policy::{ChainOrder, CollectScratch, OrderingPolicy, SemanticOrder, VanillaOrder};
pub use precipitation::{
    PRECIPITATION_GATE, PRECIPITATION_TILE, PrecipitationHit, block_tile, precipitation_hits,
};
pub use random_pick::{RandomHit, RandomPick, RandomPicks, draw_random_picks};
pub use random_step::{TileRun, TileScratch, random_step};
pub use random_tick_table::{RandomTickTable, RandomTicks};
pub use scalar::{GameTick, ShardId};
pub use sequence::{SequenceClock, SubTick, TickKey};
pub use shard::{BlockShard, Env, KernelConfig, Phase, PhaseInput, StepAt};
pub use step::step;
pub use step_blocks::StepBlocks;
pub use step_schedule::StepSchedule;
pub use step_updates::StepUpdates;
pub use step_writes::StepWrites;
pub use stream::{SectionStreams, StreamKey, StreamSeed};
pub use tick_queue::{
    Collected, PositionedTick, Queued, SavedTick, SectionOccupied, SectionTicks, SectionTicksRef,
    TickQueue,
};
pub use ticking_positions::{TickingPositions, TickingSectionMut};
pub use tile_task::{Serial, Spread};

bitflags::bitflags! {
    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub struct BlockUpdateFlags: u32 {
        const NEIGHBORS = 1;
        const CLIENTS   = 2;
        const INVISIBLE = 4;
        const IMMEDIATE = 8;
        const KNOWN_SHAPE = 16;
        const SUPPRESS_DROPS = 32;
        const MOVE_BY_PISTON = 64;
        const SKIP_SHAPE_UPDATE_ON_WIRE = 128;
        const SKIP_BLOCK_ENTITY_SIDEEFFECTS = 256;
        const SKIP_ON_PLACE = 512;
        const NONE = BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDEEFFECTS.bits() | BlockUpdateFlags::INVISIBLE.bits();
        const ALL = BlockUpdateFlags::NEIGHBORS.bits() | BlockUpdateFlags::CLIENTS.bits();
        const ALL_IMMEDIATE = BlockUpdateFlags::ALL.bits() | BlockUpdateFlags::IMMEDIATE.bits();
    }
}

#[cfg(test)]
mod tests {
    use crate::tick_queue::{QueuedTick, SectionQueue};
    use crate::{BlockWrite, Collected, Message, QueuedEvent, UpdateRequest};
    use mcrs_minecraft_scheduled_tick::Kinds;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Narrow;

    impl Kinds for Narrow {
        type Block = u16;
        type Fluid = u16;
    }

    #[test]
    fn multiplied_types_stay_within_their_pinned_sizes() {
        assert!(size_of::<QueuedTick<u16>>() <= 24);
        assert!(size_of::<Collected<u16>>() <= 24);
        assert!(size_of::<QueuedEvent<u16>>() <= 32);
        assert!(size_of::<SectionQueue<u16>>() <= 80);
        assert!(size_of::<UpdateRequest<Narrow>>() <= 24);
        assert!(size_of::<Message<Narrow>>() <= 56);
        assert!(size_of::<BlockWrite>() <= 24);
    }
}
