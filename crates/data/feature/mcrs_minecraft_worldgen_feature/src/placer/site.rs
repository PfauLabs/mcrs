use mcrs_minecraft_block::StateMask;
use std::ops::Range;

use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_scheduled_tick::PendingTick;
use mcrs_voxel::{BlockPos, BlockStateId};

use super::{DeniedAccesses, GenerationKinds, Reach, WorldGenVolume, WorldStates, column_height};

pub struct Site<'a, W, R = WorldgenRandom> {
    pub volume: &'a mut W,
    pub states: &'a WorldStates,
    pub denied: &'a mut DeniedAccesses,
    pub rng: &'a mut R,
}

impl<W: WorldGenVolume, R> Site<'_, W, R> {
    pub fn reborrow(&mut self) -> Site<'_, W, R> {
        Site {
            volume: self.volume,
            states: self.states,
            denied: self.denied,
            rng: self.rng,
        }
    }

    pub fn with_rng<'s>(&'s mut self, rng: &'s mut LegacyRandom) -> Site<'s, W, LegacyRandom> {
        Site {
            volume: self.volume,
            states: self.states,
            denied: self.denied,
            rng,
        }
    }

    pub fn get(&mut self, p: BlockPos) -> VoxelId {
        read(self.volume, self.states, p)
    }

    pub fn set(&mut self, p: BlockPos, state: VoxelId) {
        if self.volume.reach(p) == Reach::OutsideExtent {
            return;
        }
        if let Some(state) = BlockStateId::checked(state.0, self.states.state_count.0)
            && self.volume.write(p, state).is_err()
        {
            self.denied.record(p);
        }
    }

    pub fn add_block_entity(&mut self, entity: TypedBlockEntity) {
        let at = entity.position();
        match SavedBlockEntity::from_typed(entity) {
            Ok(entity) => self.place_block_entity(at, entity),
            Err(_) => self.denied.record(at),
        }
    }

    pub fn place_block_entity(&mut self, at: BlockPos, entity: SavedBlockEntity) {
        if self.volume.reach(at) == Reach::OutsideExtent {
            return;
        }
        if self.volume.set_block_entity(at, entity).is_err() {
            self.denied.record(at);
        }
    }

    pub fn schedule(&mut self, tick: PendingTick<GenerationKinds>) {
        let at = tick.pos();
        if self.volume.reach(at) == Reach::OutsideExtent {
            return;
        }
        if self.volume.schedule_tick(tick).is_err() {
            self.denied.record(at);
        }
    }

    pub fn is_air(&mut self, p: BlockPos) -> bool {
        let state = self.get(p);
        self.states.air_states.contains(state.0 as usize)
    }

    pub fn holds(&mut self, mask: &StateMask, p: BlockPos) -> bool {
        mask.contains(self.get(p).0 as usize)
    }

    pub fn set_unless(&mut self, unless: &StateMask, p: BlockPos, state: VoxelId) -> bool {
        if self.holds(unless, p) {
            return false;
        }
        self.set(p, state);
        true
    }

    pub fn height(&mut self, kind: HeightmapName, x: i32, z: i32) -> i32 {
        column_height(&*self.volume, kind, x, z)
    }

    pub fn any_height_at_least(
        &mut self,
        kind: HeightmapName,
        xs: Range<i32>,
        zs: Range<i32>,
        floor: i32,
    ) -> bool {
        self.volume.reaches_height(kind, xs, zs, floor)
    }

    pub fn biome(&mut self, p: BlockPos) -> u8 {
        self.volume.biome(p)
    }

    pub fn would_survive(&mut self, state: VoxelId, p: BlockPos) -> bool {
        let volume: &W = self.volume;
        let states = self.states;
        volume.survives(state, p, |q| read(volume, states, q))
    }
}

fn read<W: WorldGenVolume>(volume: &W, states: &WorldStates, p: BlockPos) -> VoxelId {
    match volume.reach(p) {
        Reach::Area => volume.voxel_in_area(p),
        Reach::OutsideExtent => states.void_air,
        Reach::OutsideArea => states.air,
    }
}
