#![expect(
    clippy::expect_used,
    reason = "test support reports a failure by panicking"
)]

use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_scheduled_tick::{PendingTick, ScheduleTicks};
use mcrs_minecraft_volume::{
    Access, BlockEntityVolume, BlockEntityVolumeMut, BoxVolume, Denied, HeightVolume, Unavailable,
    Volume, VoxelStore, VoxelStoreMut,
};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_value_provider::HeightContext;

use mcrs_minecraft_block_entity::GeneratedBlockEntity;

use std::collections::HashMap;

use super::{
    DeniedAccesses, GenerationKinds, Site, StateCount, WorldGenVolume, WorldStates, mask_of,
    set_held,
};

const ARENA_RADIUS: i32 = 4;
const ARENA_TOP: i32 = 399;

fn test_state(voxel: VoxelId) -> BlockStateId {
    BlockStateId::checked(voxel.0, StateCount::default().0).expect("a test world has no table")
}

type HeightFn = Box<dyn Fn(&BoxVolume, HeightmapName, i32, i32) -> i32>;

pub struct BoxRegion {
    pub blocks: BoxVolume,
    pub world: WorldStates,
    pub extent: HeightContext,
    pub biome: u8,
    pub height: HeightFn,
    pub column_heights: HashMap<(i32, i32), i32>,
    pub writes: Vec<(BlockPos, VoxelId)>,
    pub ticks: Vec<PendingTick<GenerationKinds>>,
    pub block_entities: Vec<GeneratedBlockEntity>,
}

impl BoxRegion {
    pub fn new(min: BlockPos, max: BlockPos, fill: VoxelId) -> Self {
        BoxRegion {
            blocks: BoxVolume::filled(BoundingBox { min, max }, test_state(fill))
                .expect("a test box fits in memory"),
            world: WorldStates::default(),
            extent: HeightContext {
                min_y: min.y,
                depth: max.y - min.y + 1,
                sea_level: 63,
            },
            biome: 0,
            height: Box::new(move |_, _, _, _| max.y + 1),
            column_heights: HashMap::new(),
            writes: Vec::new(),
            ticks: Vec::new(),
            block_entities: Vec::new(),
        }
    }

    pub fn columns(radius: i32, min_y: i32, max_y: i32, fill: VoxelId) -> Self {
        Self::new(
            BlockPos::new(-radius * 16, min_y, -radius * 16),
            BlockPos::new(radius * 16 + 15, max_y, radius * 16 + 15),
            fill,
        )
    }

    pub fn arena() -> Self {
        let mut region = Self::columns(ARENA_RADIUS, -64, ARENA_TOP, VoxelId(0))
            .with_height(|_, _, _, _| i32::MIN);
        region.extent = HeightContext {
            min_y: -64,
            depth: 384,
            sea_level: 63,
        };
        region.world.air = VoxelId(0);
        region.world.air_states = mask_of([0u16]);
        region
    }

    pub fn arena_with(blocks: impl IntoIterator<Item = ((i32, i32, i32), VoxelId)>) -> Self {
        let mut region = Self::arena();
        for ((x, y, z), voxel) in blocks {
            region.seed(BlockPos::new(x, y, z), voxel);
        }
        region
    }

    pub fn clear(&mut self) {
        let air = test_state(self.world.air);
        for y in self.blocks.bounds().min.y..=self.blocks.bounds().max.y {
            self.blocks.fill_layer(y, air);
        }
    }

    pub fn written(&self) -> Vec<((i32, i32, i32), VoxelId)> {
        self.writes
            .iter()
            .map(|&(at, voxel)| ((at.x, at.y, at.z), voxel))
            .collect()
    }

    pub fn set_height(&mut self, x: i32, z: i32, height: i32) {
        self.column_heights.insert((x, z), height);
    }

    pub fn floor(mut self, top: i32, id: VoxelId) -> Self {
        for y in self.blocks.bounds().min.y..=top {
            self.blocks.fill_layer(y, test_state(id));
        }
        self
    }

    pub fn seed(&mut self, at: BlockPos, voxel: VoxelId) {
        self.blocks.set_voxel(at, test_state(voxel));
    }

    pub fn seed_layer(&mut self, y: i32, voxel: VoxelId) {
        self.blocks.fill_layer(y, test_state(voxel));
    }

    pub fn with_height(
        mut self,
        height: impl Fn(&BoxVolume, HeightmapName, i32, i32) -> i32 + 'static,
    ) -> Self {
        self.height = Box::new(height);
        self
    }
}

impl Volume for BoxRegion {
    fn bounds(&self) -> BoundingBox {
        self.blocks.bounds()
    }

    fn access(&self, section: SectionPos) -> Access {
        self.blocks.access(section)
    }
}

impl VoxelStore for BoxRegion {
    fn voxel(&self, at: BlockPos) -> BlockStateId {
        self.blocks.voxel(at)
    }
}

impl VoxelStoreMut for BoxRegion {
    fn set_voxel(&mut self, at: BlockPos, state: BlockStateId) -> BlockStateId {
        if self.contains(at) {
            self.writes.push((at, VoxelId(state.number())));
        }
        self.blocks.set_voxel(at, state)
    }
}

impl HeightVolume for BoxRegion {
    fn heightmap(&self, kind: HeightmapName, x: i32, z: i32) -> Result<i32, Unavailable> {
        Ok(self
            .column_heights
            .get(&(x, z))
            .copied()
            .unwrap_or_else(|| (self.height)(&self.blocks, kind, x, z)))
    }
}

impl ScheduleTicks<GenerationKinds> for BoxRegion {
    fn schedule_tick(&mut self, tick: PendingTick<GenerationKinds>) -> Result<(), Denied> {
        if !self.contains(tick.pos()) {
            return Err(Denied::Outside);
        }
        self.ticks.push(tick);
        Ok(())
    }
}

impl BlockEntityVolume for BoxRegion {
    type BlockEntity = GeneratedBlockEntity;

    fn block_entity(&self, at: BlockPos) -> Result<Option<&GeneratedBlockEntity>, Unavailable> {
        if !self.contains(at) {
            return Err(Unavailable::Outside);
        }
        Ok(self
            .block_entities
            .iter()
            .find(|held| held.position() == at))
    }
}

impl BlockEntityVolumeMut for BoxRegion {
    fn set_block_entity(
        &mut self,
        at: BlockPos,
        entity: GeneratedBlockEntity,
    ) -> Result<Option<GeneratedBlockEntity>, Denied> {
        if !self.contains(at) {
            return Err(Denied::Outside);
        }
        Ok(set_held(&mut self.block_entities, at, entity))
    }

    fn block_entity_mut(
        &mut self,
        at: BlockPos,
    ) -> Result<Option<&mut GeneratedBlockEntity>, Denied> {
        if !self.contains(at) {
            return Err(Denied::Outside);
        }
        Ok(self
            .block_entities
            .iter_mut()
            .find(|held| held.position() == at))
    }
}

impl WorldGenVolume for BoxRegion {
    fn biome(&mut self, _: BlockPos) -> u8 {
        self.biome
    }

    fn extent(&self) -> HeightContext {
        self.extent
    }

    fn survives(&self, _: VoxelId, _: BlockPos, _: impl FnMut(BlockPos) -> VoxelId) -> bool {
        true
    }
}

pub fn with_site<R, T>(
    volume: &mut BoxRegion,
    rng: &mut R,
    run: impl FnOnce(&mut Site<'_, BoxRegion, R>) -> T,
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
