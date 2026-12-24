use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_engine_columns::GenerationPin;
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_voxel::ColumnPos;

pub(crate) enum GenerationInput {
    Context(Box<DimensionWorldgen>),
    Want {
        column: ColumnPos,
        pin: GenerationPin,
    },
    Views {
        views: Vec<ChunkTrackingView>,
        coverage: Vec<ColumnCoverage>,
    },
    Centres(Vec<ColumnPos>),
}
