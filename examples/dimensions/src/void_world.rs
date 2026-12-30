use std::convert::Infallible;

use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_world_preset::chunk_generator::GeneratorSettings;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, PlanInputs};
use mcrs_voxel::ColumnPos;
use serde::{Deserialize, Serialize};

/// A world with no block, and the shortest generator: no settings and no plan.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VoidWorld {}

impl GeneratorSettings for VoidWorld {
    const TYPE: ResourceLocation<'static> = rl!("example:void");
}

impl ColumnGenerator for VoidWorld {
    type Plan = ();
    type Error = Infallible;

    fn plan(&self, _: &PlanInputs<'_>) -> Result<(), Infallible> {
        Ok(())
    }

    // The engine gives a column of air, so a void leaves it as it is.
    fn column((): &(), _: ColumnPos, _: &mut ColumnDraft) {}
}
