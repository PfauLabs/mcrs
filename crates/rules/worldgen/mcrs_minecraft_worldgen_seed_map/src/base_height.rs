use crate::height_probe::HeightProbe;
use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_heightmap::HeightmapKinds;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_worldgen_aquifer::aquifer::FluidField;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::FINAL_DENSITY;
use mcrs_minecraft_worldgen_density_router::{NoiseRouter, NoiseTerrain};

pub fn volume_barrier<'a>(
    terrain: &'a NoiseTerrain,
    ws: &'a mut Workspace,
    volume: &'a SampleGrid,
    barrier: &'a mut Vec<f32>,
) -> impl FnMut(i32, i32, i32) -> f64 + 'a {
    barrier.clear();
    let barrier_root = terrain.aquifer.as_ref().map(|aquifer| aquifer.barrier);
    move |bx: i32, by: i32, bz: i32| {
        let Some(root) = barrier_root else {
            return 0.0;
        };
        if barrier.is_empty() {
            barrier.resize(volume.len(), 0.0);
            terrain.router.fill_roots(ws, volume, &[root], barrier);
        }
        volume
            .index_of_block(bx, by, bz)
            .and_then(|at| barrier.get(at))
            .map_or(0.0, |&value| f64::from(value))
    }
}

pub fn column_block(
    default_block: VoxelId,
    density: f32,
    fluid: &mut FluidField<'_>,
    x: i32,
    y: i32,
    z: i32,
    barrier: &mut impl FnMut(i32, i32, i32) -> f64,
) -> VoxelId {
    if density > 0.0 {
        return default_block;
    }
    fluid
        .substance_settled(x, y, z, f64::from(density), barrier)
        .unwrap_or(default_block)
}

pub fn heightmap_kind(name: HeightmapName) -> HeightmapKinds {
    match name {
        HeightmapName::WorldSurfaceWg | HeightmapName::WorldSurface => HeightmapKinds::SURFACE,
        HeightmapName::OceanFloorWg | HeightmapName::OceanFloor => HeightmapKinds::SOLID,
        HeightmapName::MotionBlocking => HeightmapKinds::MOTION,
        HeightmapName::MotionBlockingNoLeaves => HeightmapKinds::NO_LEAVES,
    }
}

pub fn extent(router: &NoiseRouter) -> HeightContext {
    HeightContext {
        min_y: router.noise.min_y,
        depth: router.noise.height.get() as i32,
        sea_level: router.sea_level,
    }
}

pub fn base_height(
    terrain: &NoiseTerrain,
    probe: &mut HeightProbe,
    opaque: impl Fn(VoxelId) -> bool,
    x: i32,
    z: i32,
    accessor_min_y: i32,
    accessor_height: i32,
) -> i32 {
    let ColumnStates { min_y, states } =
        base_column(terrain, probe, x, z, accessor_min_y, accessor_height);
    states
        .iter()
        .rposition(|state| opaque(*state))
        .map_or(min_y, |index| min_y + index as i32 + 1)
}

pub struct ColumnStates {
    pub min_y: i32,
    pub states: Vec<VoxelId>,
}

pub fn base_column(
    terrain: &NoiseTerrain,
    probe: &mut HeightProbe,
    x: i32,
    z: i32,
    accessor_min_y: i32,
    accessor_height: i32,
) -> ColumnStates {
    let HeightProbe {
        ws,
        fluid: fluid_ws,
        lattice,
        aquifer: memory,
    } = probe;
    let router = &terrain.router;
    let min_y = router.noise.min_y.max(accessor_min_y);
    let height = (router.noise.min_y + router.noise.height.get() as i32)
        .min(accessor_min_y + accessor_height)
        - min_y;
    if height <= 0 {
        return ColumnStates {
            min_y,
            states: Vec::new(),
        };
    }
    let volume = SampleGrid::dense(IVec3::new(1, height, 1), IVec3::new(x, min_y, z));
    let mut density = vec![0.0f32; volume.len()];
    lattice.pin(router, ws, x, z);
    router.fill_roots(ws, &volume, &[FINAL_DENSITY], &mut density);
    let (min, max) = (
        IVec3::new(x, min_y, z),
        IVec3::new(x, min_y + height - 1, z),
    );
    let mut cells = AquiferCells::default();
    let mut fluid = FluidField::new(terrain, memory, &mut cells, fluid_ws, min, max);
    let mut barrier_buffer = Vec::new();
    let mut barrier_at = volume_barrier(terrain, ws, &volume, &mut barrier_buffer);
    let mut states = vec![VoxelId(0); height as usize];
    for (y, (state, &value)) in states.iter_mut().zip(&density).enumerate().rev() {
        *state = column_block(
            router.default_block_state,
            value,
            &mut fluid,
            x,
            volume.block_y(y as i32),
            z,
            &mut barrier_at,
        );
    }
    fluid.keep_memory(memory);
    ColumnStates { min_y, states }
}
