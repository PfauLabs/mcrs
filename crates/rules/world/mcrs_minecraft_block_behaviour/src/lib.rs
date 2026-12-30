#![no_std]
#![deny(clippy::arithmetic_side_effects)]

extern crate alloc;

mod behaviour;
mod block_facts;
mod movement;
mod placement;
mod step_blocks;
mod step_schedule;
mod step_updates;
mod step_writes;
mod world_kinds;

pub use behaviour::BlockBehaviour;
pub use block_facts::{BlockFacts, FactFlags, StateFacts};
pub use movement::Movement;
pub use placement::{OtherPart, PlaceRequest, PlacedCell, Placement, WriteKind, WriteRefusal};
pub use step_blocks::StepBlocks;
pub use step_schedule::StepSchedule;
pub use step_updates::StepUpdates;
pub use step_writes::StepWrites;
pub use world_kinds::WorldKinds;
