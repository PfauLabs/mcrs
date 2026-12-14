use rustc_hash::FxHashMap as HashMap;

use mcrs_minecraft_chunk::VoxelId;

use crate::mossy_carpet::MossyCarpetStates;

#[derive(Clone, Debug, Default)]
pub struct BlockTables {
    pub double_plants: HashMap<u16, DoublePlant>,
    pub mossy_carpet: Option<MossyCarpetStates>,
    pub snowy: HashMap<VoxelId, VoxelId>,
    pub waterlogging: Waterlogging,
    pub vine: Option<[VoxelId; 6]>,
    pub mushroom_faces: MushroomFaces,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoubleHalf {
    Lower,
    Upper,
}

#[derive(Clone, Debug)]
pub struct DoublePlant {
    pub lower: VoxelId,
    pub upper: VoxelId,
    pub waterlogged: Option<(VoxelId, VoxelId)>,
}

impl DoublePlant {
    pub fn half(&self, half: DoubleHalf, waterlogged: bool) -> VoxelId {
        match (waterlogged, self.waterlogged, half) {
            (true, Some((_, wet_upper)), DoubleHalf::Upper) => wet_upper,
            (true, Some((wet_lower, _)), DoubleHalf::Lower) => wet_lower,
            (_, _, DoubleHalf::Upper) => self.upper,
            (_, _, DoubleHalf::Lower) => self.lower,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Waterlogging {
    pub water: VoxelId,
    pub flooded: HashMap<u16, VoxelId>,
}

pub(crate) fn face_index(up: bool, west: bool, east: bool, north: bool, south: bool) -> usize {
    usize::from(up) << 4
        | usize::from(west) << 3
        | usize::from(east) << 2
        | usize::from(north) << 1
        | usize::from(south)
}

#[derive(Clone, Debug, Default)]
pub struct MushroomFaces {
    entries: HashMap<u16, FaceEntry>,
}

#[derive(Clone, Copy, Debug)]
struct FaceEntry {
    up: bool,
    by_faces: [VoxelId; 32],
}

impl MushroomFaces {
    pub fn insert(&mut self, state: VoxelId, up: bool, by_faces: [VoxelId; 32]) {
        self.entries.insert(state.0, FaceEntry { up, by_faces });
    }

    pub fn with_faces(
        &self,
        state: VoxelId,
        up: Option<bool>,
        west: bool,
        east: bool,
        north: bool,
        south: bool,
    ) -> VoxelId {
        self.entries
            .get(&state.0)
            .and_then(|entry| {
                let index = face_index(up.unwrap_or(entry.up), west, east, north, south);
                entry.by_faces.get(index).copied()
            })
            .unwrap_or(state)
    }
}
