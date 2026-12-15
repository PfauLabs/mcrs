use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_minecraft_worldgen_terrain::{ColumnPlan, GenerationPlanner, PlanBuffers};
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;

#[must_use]
pub fn plan_alone(ctx: &DimensionWorldgen, col: ColumnPos) -> ColumnPlan {
    let mut planner = GenerationPlanner::default();
    let mut buffers = PlanBuffers::default();
    let inputs = ctx.terrain.plan_inputs(Some(&*ctx.structures));
    planner
        .plan_now(&inputs, col, &mut buffers)
        .unwrap_or_default()
}

#[must_use]
pub fn starts_alone(
    ctx: &DimensionWorldgen,
    col: ColumnPos,
    rung: usize,
) -> Vec<(ColumnPos, Start)> {
    let mut planner = GenerationPlanner::default();
    let mut buffers = PlanBuffers::default();
    let inputs = ctx.terrain.plan_inputs(Some(&*ctx.structures));
    ctx.decoration
        .structure_steps(rung)
        .and_then(|steps| planner.starts_now(&inputs, col, &steps, &mut buffers))
        .unwrap_or_default()
}
