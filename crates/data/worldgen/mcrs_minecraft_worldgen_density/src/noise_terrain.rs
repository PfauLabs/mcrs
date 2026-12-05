use crate::aquifer_config::AquiferConfig;
use crate::beta::BetaTerrainNoises;
use crate::router::NoiseRouter;

pub struct NoiseTerrain {
    pub router: NoiseRouter,
    pub aquifer: Option<AquiferConfig>,
    pub beta: Option<BetaTerrainNoises>,
}
