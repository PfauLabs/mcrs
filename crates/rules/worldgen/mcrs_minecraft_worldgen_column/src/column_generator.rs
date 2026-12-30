use std::error::Error;

use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_world_preset::chunk_generator::{DEFAULT_SEA_LEVEL, GeneratorSettings};
use mcrs_voxel::ColumnPos;

use crate::column_draft::ColumnDraft;
use crate::plan_inputs::PlanInputs;
use mcrs_minecraft_world_preset::GeneratorSpawn;

pub trait ColumnGenerator: GeneratorSettings + Send + Sync + 'static {
    type Plan: Send + Sync + 'static;
    type Error: Error;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<Self::Plan, Self::Error>;

    fn spawn(&self, _: &Self::Plan, _: ColumnLayout) -> GeneratorSpawn {
        GeneratorSpawn::default()
    }

    fn sea_level(&self, _: &Self::Plan) -> i32 {
        DEFAULT_SEA_LEVEL
    }

    fn column(plan: &Self::Plan, at: ColumnPos, out: &mut ColumnDraft);
}
