use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_scheduled_tick::TickUrgency;
use mcrs_voxel::{BlockPos, SectionPos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredTick<T> {
    pub pos: BlockPos,
    pub kind: T,
    pub delay: i32,
    pub priority: TickUrgency,
}

impl<T> StoredTick<T> {
    #[must_use]
    pub fn new(pos: BlockPos, kind: T, delay: i32, priority: TickUrgency) -> Self {
        Self {
            pos,
            kind,
            delay,
            priority,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnTicks {
    pub block: Vec<StoredTick<Id<Block>>>,
    pub fluid: Vec<StoredTick<Id<Fluid>>>,
}

impl ColumnTicks {
    #[must_use]
    pub fn new(block: Vec<StoredTick<Id<Block>>>, fluid: Vec<StoredTick<Id<Fluid>>>) -> Self {
        Self { block, fluid }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.block.is_empty() && self.fluid.is_empty()
    }

    pub fn retain_rows(&mut self, rows: &[i32]) {
        let kept = |pos: BlockPos| rows.contains(&SectionPos::from(pos).y);
        self.block.retain(|tick| kept(tick.pos));
        self.fluid.retain(|tick| kept(tick.pos));
    }
}
