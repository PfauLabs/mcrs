use std::sync::Arc;

use mcrs_minecraft_engine_columns::GenerationPin;
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_minecraft_worldgen_generator::stages::FeatureDecoration;
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_terrain::TerrainContext;
use mcrs_voxel::ColumnPos;

pub(crate) struct NoiseContext {
    pub(crate) terrain: TerrainContext,
    pub(crate) structures: Option<Arc<StructureIndex>>,
    pub(crate) decoration: FeatureDecoration,
}

pub(crate) enum GenerationInput {
    Context(Box<NoiseContext>),
    Want {
        column: ColumnPos,
        pin: GenerationPin,
    },
    Views(Vec<ChunkTrackingView>),
}
