#![deny(clippy::arithmetic_side_effects)]

mod event_queue;
mod policy;
mod section;
mod tick_queue;

pub use event_queue::{BlockEvent, DrainEnd, Drained, EventQueue, QueuedEvent};
pub use policy::{ChainOrder, CollectScratch, OrderingPolicy, SemanticOrder, VanillaOrder};
pub use tick_queue::{
    Collected, PositionedTick, Queued, SavedTick, SectionOccupied, SectionTicks, SectionTicksRef,
    TickQueue,
};

#[cfg(test)]
mod tests {
    use crate::tick_queue::{QueuedTick, SectionQueue};
    use crate::{Collected, QueuedEvent};

    #[test]
    fn multiplied_types_stay_within_their_pinned_sizes() {
        assert!(size_of::<QueuedTick<u16>>() <= 24);
        assert!(size_of::<Collected<u16>>() <= 24);
        assert!(size_of::<QueuedEvent<u16>>() <= 32);
        assert!(size_of::<SectionQueue<u16>>() <= 80);
    }
}
