use std::sync::Arc;

use mcrs_voxel::BlockStateId;

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RandomTicks: u8 {
        const BLOCK = 1;
        const FLUID = 2;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RandomTickTable {
    kinds: Arc<[RandomTicks]>,
}

impl RandomTickTable {
    pub fn new(
        states: impl IntoIterator<Item = BlockStateId>,
        mut kinds_of: impl FnMut(BlockStateId) -> RandomTicks,
    ) -> Self {
        let mut kinds: Vec<RandomTicks> = Vec::new();
        for state in states {
            let ticks = kinds_of(state);
            if ticks.is_empty() {
                continue;
            }
            let index = state.index();
            if kinds.len() <= index {
                kinds.resize(index.saturating_add(1), RandomTicks::empty());
            }
            if let Some(slot) = kinds.get_mut(index) {
                *slot = ticks;
            }
        }
        Self {
            kinds: kinds.into(),
        }
    }

    #[must_use]
    pub fn kinds(&self, state: BlockStateId) -> RandomTicks {
        self.kinds.get(state.index()).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn ticks(&self, state: BlockStateId) -> bool {
        !self.kinds(state).is_empty()
    }
}
