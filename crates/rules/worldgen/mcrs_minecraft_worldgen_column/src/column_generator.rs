use std::error::Error;

use mcrs_minecraft_resource::ResourceLocation;
use mcrs_voxel::ColumnPos;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::column_draft::ColumnDraft;
use crate::plan_inputs::PlanInputs;

pub trait ColumnGenerator: Serialize + DeserializeOwned + Send + Sync + 'static {
    const TYPE: ResourceLocation<'static>;

    type Plan: Send + Sync + 'static;
    type Error: Error;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<Self::Plan, Self::Error>;

    fn column(plan: &Self::Plan, at: ColumnPos, out: &mut ColumnDraft);
}
