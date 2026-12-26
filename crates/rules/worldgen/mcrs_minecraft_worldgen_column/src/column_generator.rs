use std::error::Error;

use mcrs_minecraft_world_preset::chunk_generator::GeneratorSettings;
use mcrs_voxel::ColumnPos;

use crate::column_draft::ColumnDraft;
use crate::plan_inputs::PlanInputs;

pub trait ColumnGenerator: GeneratorSettings + Send + Sync + 'static {
    type Plan: Send + Sync + 'static;
    type Error: Error;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<Self::Plan, Self::Error>;

    fn column(plan: &Self::Plan, at: ColumnPos, out: &mut ColumnDraft);
}
