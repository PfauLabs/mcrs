use mcrs_minecraft_engine_columns::GenerationPin;
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_minecraft_worldgen_generator::stages::FillContext;
use mcrs_voxel::ColumnPos;

pub(crate) enum GenerationInput {
    Context(Box<FillContext>),
    Want {
        column: ColumnPos,
        pin: GenerationPin,
    },
    Views(Vec<ChunkTrackingView>),
}
