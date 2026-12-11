use rustc_hash::FxHashMap as HashMap;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_feature::placer::StateMask;

use crate::survive::SurviveRule;
use crate::trunk::TreeStates;

#[derive(Clone, Debug)]
pub struct TreePalette {
    pub vines: StateMask,
    pub shelf_mushrooms: StateMask,
    pub vine_side: [VoxelId; 4],
    pub bee_nest: VoxelId,
    pub cocoa: [[VoxelId; 4]; 3],
    pub shelf_mushroom: [[VoxelId; 4]; 2],
    pub pale_hanging_moss: [VoxelId; 2],
    pub creaking_heart: VoxelId,
}

#[derive(Clone, Debug, Default)]
pub struct LeafDistances {
    entries: HashMap<u16, LeafEntry>,
}

#[derive(Clone, Copy, Debug)]
struct LeafEntry {
    distance: u8,
    by_distance: [VoxelId; 7],
}

impl LeafDistances {
    pub fn insert(&mut self, state: VoxelId, distance: u8, by_distance: [VoxelId; 7]) {
        self.entries.insert(
            state.0,
            LeafEntry {
                distance,
                by_distance,
            },
        );
    }

    pub fn distance_at(&self, state: VoxelId) -> Option<u8> {
        self.entries.get(&state.0).map(|entry| entry.distance)
    }

    pub fn with_distance(&self, state: VoxelId, distance: u8) -> VoxelId {
        match self.entries.get(&state.0) {
            Some(entry) => usize::from(distance)
                .checked_sub(1)
                .and_then(|index| entry.by_distance.get(index))
                .copied()
                .unwrap_or(state),
            None => state,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TreeTables {
    pub states: TreeStates,
    pub palette: TreePalette,
    pub leaf_distance: LeafDistances,
    pub survive: HashMap<Id<Block>, SurviveRule>,
}
