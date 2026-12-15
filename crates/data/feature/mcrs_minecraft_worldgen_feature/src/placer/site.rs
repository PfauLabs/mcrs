use std::ops::Range;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_scheduled_tick::PendingTick;
use mcrs_minecraft_volume::Denied;
use mcrs_voxel::{BlockPos, BlockStateId};

use super::{
    AccessKind, DeniedAccesses, GenerationKinds, Reach, WorldGenVolume, WorldStates, column_height,
};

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

    pub fn with_rng<'s, Q>(&'s mut self, rng: &'s mut Q) -> Site<'s, W, Q> {
        Site {
            volume: self.volume,
            states: self.states,
            denied: self.denied,
            rng,
        }
    }

    pub fn get(&mut self, p: BlockPos) -> VoxelId {
        read(self.volume, self.states, self.denied, p)
    }

    pub fn set(&mut self, p: BlockPos, state: VoxelId) {
        if self.volume.reach(p) == Reach::OutsideExtent {
            return;
        }
        if let Some(state) = BlockStateId::checked(state.0, self.states.state_count.0)
            && let Err(why) = self.volume.write(p, state)
        {
            self.denied.record(p, AccessKind::Write, why);
        }
    }

    pub fn add_block_entity(&mut self, entity: GeneratedBlockEntity) {
        let at = entity.position();
        if self.volume.reach(at) == Reach::OutsideExtent {
            return;
        }
        if let Err(why) = self.volume.set_block_entity(at, entity) {
            self.denied.record(at, AccessKind::Write, why);
        }
    }

    pub fn schedule(&mut self, tick: PendingTick<GenerationKinds>) {
        let at = tick.pos();
        if self.volume.reach(at) == Reach::OutsideExtent {
            return;
        }
        if let Err(why) = self.volume.schedule_tick(tick) {
            self.denied.record(at, AccessKind::Write, why);
        }
    }

    pub fn is_air(&mut self, p: BlockPos) -> bool {
        let state = self.get(p);
        self.states.air_states.contains(state.0 as usize)
    }

    pub fn holds(&mut self, mask: &FixedBitSet, p: BlockPos) -> bool {
        mask.contains(self.get(p).0 as usize)
    }

    pub fn set_unless(&mut self, unless: &FixedBitSet, p: BlockPos, state: VoxelId) -> bool {
        if self.holds(unless, p) {
            return false;
        }
        self.set(p, state);
        true
    }

    pub fn height(&mut self, kind: HeightmapName, x: i32, z: i32) -> i32 {
        let denied = &mut *self.denied;
        column_height(&*self.volume, kind, x, z, |at, why| {
            denied.record(at, AccessKind::Read, why);
        })
    }

    pub fn any_height_at_least(
        &mut self,
        kind: HeightmapName,
        xs: Range<i32>,
        zs: Range<i32>,
        floor: i32,
    ) -> bool {
        let denied = &mut *self.denied;
        self.volume.reaches_height(kind, xs, zs, floor, |at, why| {
            denied.record(at, AccessKind::Read, why);
        })
    }

    pub fn biome(&mut self, p: BlockPos) -> u16 {
        let refused = match self.volume.reach(p) {
            Reach::OutsideArea => Denied::Outside,
            Reach::Area | Reach::OutsideExtent => match self.volume.biome_at(p) {
                Ok(biome) => return biome,
                Err(why) => Denied::from(why),
            },
        };
        match self.volume.far_biome(p) {
            Ok(biome) => {
                self.denied.record(p, AccessKind::Read, refused);
                biome
            }
            Err(failure) => {
                self.denied.record(p, AccessKind::Read, failure);
                failure.substitute()
            }
        }
    }

    pub fn would_survive(&mut self, state: VoxelId, p: BlockPos) -> bool {
        let volume: &W = self.volume;
        let (states, denied) = (self.states, &mut *self.denied);
        volume.survives(state, p, |q| read(volume, states, denied, q))
    }
}

fn read<W: WorldGenVolume>(
    volume: &W,
    states: &WorldStates,
    denied: &mut DeniedAccesses,
    p: BlockPos,
) -> VoxelId {
    match volume.reach(p) {
        Reach::Area => volume.voxel_in_area(p),
        Reach::OutsideExtent => states.void_air,
        Reach::OutsideArea => {
            denied.record(p, AccessKind::Read, Denied::Outside);
            states.air
        }
    }
}
