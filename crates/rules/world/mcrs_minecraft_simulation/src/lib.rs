#![deny(clippy::arithmetic_side_effects)]

mod access;
mod behaviour;
mod chain;
mod cx;
mod event_queue;
mod message;
mod output;
mod overlay;
mod policy;
mod random_step;
mod region;
mod section;
mod shard;
mod step;
mod step_blocks;
mod step_schedule;
mod step_updates;
mod step_writes;
mod tick_queue;
mod tile_task;

pub use access::{PartitionKind, SectionProperties, SimulatedSections, SimulationVolume};
pub use behaviour::{BlockBehaviour, BlockFacts};
pub use chain::ChainLimit;
pub use event_queue::{BlockEvent, DrainEnd, Drained, EventQueue, QueuedEvent};
pub use message::{ChainOrigin, Message, MessageBody, UpdateRequest};
pub use output::{BlockWrite, ChainLedger, Destroyed, StepError, StepOutput, StepReport};
pub use policy::{ChainOrder, CollectScratch, OrderingPolicy, SemanticOrder, VanillaOrder};
pub use random_step::{TileRun, TileScratch, random_step};
pub use shard::{BlockShard, Env, KernelConfig, Phase, PhaseInput, StepAt};
pub use step::step;
pub use step_blocks::StepBlocks;
pub use step_schedule::StepSchedule;
pub use step_updates::StepUpdates;
pub use step_writes::StepWrites;
pub use tick_queue::{
    Collected, PositionedTick, Queued, SavedTick, SectionOccupied, SectionTicks, SectionTicksRef,
    TickQueue,
};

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
