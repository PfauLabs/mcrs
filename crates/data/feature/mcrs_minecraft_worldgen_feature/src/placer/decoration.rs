use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_voxel::{BlockPos, BoundingBox};

use super::{DeniedAccesses, Site, WorldStates};

pub struct ColumnDecoration<'a, W> {
    pub volume: &'a mut W,
    pub states: &'a WorldStates,
    pub origin: BlockPos,
    pub clip: BoundingBox,
    pub seed: i64,
}

impl<W> ColumnDecoration<'_, W> {
    pub fn feature_rng(&self, step: usize, index: usize) -> WorldgenRandom {
        let seed = self
            .seed
            .wrapping_add(index as i64)
            .wrapping_add(10_000 * step as i64);
        WorldgenRandom::new(seed as u64)
    }

    pub fn site<'s>(
        &'s mut self,
        denied: &'s mut DeniedAccesses,
        rng: &'s mut WorldgenRandom,
    ) -> Site<'s, W> {
        Site {
            volume: self.volume,
            states: self.states,
            denied,
            rng,
        }
    }
}
