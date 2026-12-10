use crate::generator::RunScratch;
use mcrs_minecraft_worldgen_feature::placer::PlacerScratch;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_staging::RingCubes;

pub struct GenerationScratch {
    pub(crate) column: ColumnBlocks,
    pub(crate) decoration: DecorationScratch,
    pub(crate) cubes: RingCubes,
}

impl Default for GenerationScratch {
    fn default() -> Self {
        GenerationScratch {
            column: ColumnBlocks::new(&[]),
            decoration: DecorationScratch::default(),
            cubes: RingCubes::default(),
        }
    }
}

#[derive(Default)]
pub struct DecorationScratch {
    pub(crate) placer: PlacerScratch,
    pub(crate) pool: RunScratch,
}
