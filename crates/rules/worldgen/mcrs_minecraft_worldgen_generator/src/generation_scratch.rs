use crate::generator::RunScratch;
use mcrs_minecraft_worldgen_feature::placer::PlacerScratch;

#[derive(Default)]
pub struct DecorationScratch {
    pub(crate) placer: PlacerScratch,
    pub(crate) pool: RunScratch,
}
