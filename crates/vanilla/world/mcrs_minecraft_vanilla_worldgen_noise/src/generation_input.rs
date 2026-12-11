use std::sync::Arc;

use mcrs_minecraft_engine_columns::GenerationPin;
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_staging::RegionInputs;
use mcrs_minecraft_worldgen_terrain::TerrainContext;
use mcrs_voxel::ColumnPos;

#[derive(Clone)]
pub(crate) struct NoiseContext<D> {
    pub(crate) terrain: TerrainContext,
    pub(crate) structures: Option<Arc<StructureIndex>>,
    pub(crate) region: RegionInputs,
    pub(crate) decoration: D,
}

pub(crate) enum GenerationInput<D> {
    Context(Box<NoiseContext<D>>),
    Want {
        column: ColumnPos,
        pin: GenerationPin,
    },
    Views(Vec<ChunkTrackingView>),
}
