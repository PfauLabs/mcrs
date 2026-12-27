#![deny(clippy::arithmetic_side_effects)]

mod access;
mod chain;
mod cx;
mod message;
mod output;
mod overlay;
mod random_step;
mod region;
mod shard;
mod step;
mod tile_task;

pub use access::{SectionProperties, SimulatedSections, SimulationVolume};
pub use chain::ChainLimit;
pub use message::{CellWrite, Message, MessageBody, PlaceWrite, UpdateRequest};
pub use output::{BlockWrite, Destroyed, StepError, StepOutput, StepReport};
pub use random_step::{TileRun, TileScratch, random_step};
pub use shard::{BlockShard, Env, KernelConfig, Phase, PlaceInput, StepAt, StepState};
pub use step::{place, step, write_cells};

#[cfg(test)]
mod tests {
    use crate::{BlockWrite, Message, UpdateRequest};
    use mcrs_minecraft_scheduled_tick::Kinds;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Narrow;

    impl Kinds for Narrow {
        type Block = u16;
        type Fluid = u16;
    }

    #[test]
    fn multiplied_types_stay_within_their_pinned_sizes() {
        assert!(size_of::<UpdateRequest<Narrow>>() <= 24);
        assert!(size_of::<Message<Narrow>>() <= 56);
        assert!(size_of::<BlockWrite>() <= 24);
    }
}
