use crate::probe_lattice::ProbeLattice;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
use mcrs_minecraft_worldgen_density::program::Workspace;

#[derive(Default)]
pub struct HeightProbe {
    pub(crate) ws: Workspace,
    pub(crate) fluid: Workspace,
    pub(crate) lattice: ProbeLattice,
    pub(crate) aquifer: AquiferMemory,
    pub(crate) cells: AquiferCells,
    pub(crate) density: Vec<f32>,
    pub(crate) barrier: Vec<f32>,
}
