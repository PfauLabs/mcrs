#![no_std]
#![deny(clippy::arithmetic_side_effects)]

mod behaviour;
mod movement;
mod placement;
mod step_blocks;
mod step_schedule;
mod step_updates;
mod step_writes;
mod world_kinds;

pub use behaviour::{BlockBehaviour, BlockFacts};
pub use movement::Movement;
pub use placement::{
    PlaceRequest, Placement, WriteId, WriteIdRange, WriteIdSequence, WriteKind, WriteRefusal,
    WriteResult,
};
pub use step_blocks::StepBlocks;
pub use step_schedule::StepSchedule;
pub use step_updates::StepUpdates;
pub use step_writes::StepWrites;
pub use world_kinds::{WorldFacts, WorldKinds};
