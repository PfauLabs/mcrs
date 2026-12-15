use glam::IVec3;
use rustc_hash::FxHashMap as HashMap;
use std::sync::Arc;

use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{
    Access, BiomeVolume, HeightVolume, Unavailable, Volume, VoxelStore, VoxelStoreMut,
};
use mcrs_minecraft_worldgen_feature::placer::{
    DeniedAccesses, FarBiomeError, GenerationKinds, Site, WorldGenVolume, WorldStates,
};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

pub const AIR: VoxelId = VoxelId(0);

pub struct FakeVolume {
    pub blocks: HashMap<(i32, i32, i32), VoxelId>,
    pub heights: HashMap<(i32, i32), i32>,
    pub writes: Vec<((i32, i32, i32), VoxelId)>,
    pub ticks: Vec<mcrs_minecraft_scheduled_tick::PendingTick<GenerationKinds>>,
    pub block_entities: Vec<mcrs_minecraft_block_entity::GeneratedBlockEntity>,
    pub world: WorldStates,
}

impl Default for FakeVolume {
    fn default() -> Self {
        let mut air_states = fixedbitset::FixedBitSet::with_capacity(1);
        air_states.insert(AIR.0 as usize);
        FakeVolume {
            blocks: HashMap::default(),
            heights: HashMap::default(),
            writes: Vec::new(),
            ticks: Vec::new(),
            block_entities: Vec::new(),
            world: WorldStates {
                air: AIR,
                air_states: Arc::new(air_states),
                ..WorldStates::default()
            },
        }
    }
}

impl FakeVolume {
    pub fn with(blocks: impl IntoIterator<Item = ((i32, i32, i32), VoxelId)>) -> Self {
        FakeVolume {
            blocks: blocks.into_iter().collect(),
            ..FakeVolume::default()
        }
    }
}

impl FakeVolume {
    fn state(&self, voxel: VoxelId) -> BlockStateId {
        BlockStateId::checked(voxel.0, self.world.state_count.0).unwrap_or(BlockStateId::AIR)
    }
}

impl Volume for FakeVolume {
    fn bounds(&self) -> BoundingBox {
        BoundingBox {
            min: IVec3::splat(i32::MIN / 2).into(),
            max: IVec3::splat(i32::MAX / 2).into(),
        }
    }

    fn access(&self, _: SectionPos) -> Access {
        Access::Write
    }
}

impl VoxelStore for FakeVolume {
    fn voxel(&self, p: BlockPos) -> BlockStateId {
        self.state(self.blocks.get(&(p.x, p.y, p.z)).copied().unwrap_or(AIR))
    }
}

impl VoxelStoreMut for FakeVolume {
    fn set_voxel(&mut self, p: BlockPos, state: BlockStateId) -> BlockStateId {
        let state = VoxelId(state.number());
        self.writes.push(((p.x, p.y, p.z), state));
        let old = self.blocks.insert((p.x, p.y, p.z), state);
        self.state(old.unwrap_or(AIR))
    }
}

impl HeightVolume for FakeVolume {
    fn heightmap(&self, _kind: HeightmapName, x: i32, z: i32) -> Result<i32, Unavailable> {
        Ok(self.heights.get(&(x, z)).copied().unwrap_or(i32::MIN))
    }
}

impl BiomeVolume for FakeVolume {
    fn biome_at(&self, _: BlockPos) -> Result<u16, Unavailable> {
        Ok(0)
    }
}

impl mcrs_minecraft_scheduled_tick::ScheduleTicks<GenerationKinds> for FakeVolume {
    fn schedule_tick(
        &mut self,
        tick: mcrs_minecraft_scheduled_tick::PendingTick<GenerationKinds>,
    ) -> Result<(), mcrs_minecraft_volume::Denied> {
        self.ticks.push(tick);
        Ok(())
    }
}

impl mcrs_minecraft_volume::BlockEntityVolume for FakeVolume {
    type BlockEntity = mcrs_minecraft_block_entity::GeneratedBlockEntity;

    fn block_entity(&self, at: BlockPos) -> Result<Option<&Self::BlockEntity>, Unavailable> {
        Ok(self
            .block_entities
            .iter()
            .find(|held| held.position() == at))
    }
}

impl mcrs_minecraft_volume::BlockEntityVolumeMut for FakeVolume {
    fn set_block_entity(
        &mut self,
        at: BlockPos,
        entity: Self::BlockEntity,
    ) -> Result<Option<Self::BlockEntity>, mcrs_minecraft_volume::Denied> {
        Ok(mcrs_minecraft_worldgen_feature::placer::set_held(
            &mut self.block_entities,
            at,
            entity,
        ))
    }

    fn block_entity_mut(
        &mut self,
        at: BlockPos,
    ) -> Result<Option<&mut Self::BlockEntity>, mcrs_minecraft_volume::Denied> {
        Ok(self
            .block_entities
            .iter_mut()
            .find(|held| held.position() == at))
    }
}

impl WorldGenVolume for FakeVolume {
    fn far_biome(&mut self, _: BlockPos) -> Result<u16, FarBiomeError> {
        Ok(0)
    }

    fn extent(&self) -> HeightContext {
        HeightContext {
            min_y: -64,
            depth: 384,
            sea_level: 63,
        }
    }

    fn survives(&self, _: VoxelId, _: BlockPos, _: impl FnMut(BlockPos) -> VoxelId) -> bool {
        true
    }
}

pub fn with_site<R, T>(
    volume: &mut FakeVolume,
    rng: &mut R,
    run: impl FnOnce(&mut Site<'_, FakeVolume, R>) -> T,
) -> T {
    let states = volume.world.clone();
    let mut denied = DeniedAccesses::default();
    run(&mut Site {
        volume,
        states: &states,
        denied: &mut denied,
        rng,
    })
}
