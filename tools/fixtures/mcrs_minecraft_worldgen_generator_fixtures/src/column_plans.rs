use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_generator::stages::FillContext;
use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_minecraft_worldgen_terrain::{ColumnPlan, GenerationPlanner};
use mcrs_voxel::ColumnPos;

#[must_use]
pub fn plan_alone(ctx: &FillContext, col: ColumnPos) -> ColumnPlan {
    let mut planner = GenerationPlanner::default();
    let mut ws = Workspace::new();
    ctx.terrain
        .plan_inputs(ctx.structures.as_deref())
        .and_then(|inputs| planner.plan_now(&inputs, col, &mut ws))
        .unwrap_or_default()
}

#[must_use]
pub fn starts_alone(ctx: &FillContext, col: ColumnPos, rung: usize) -> Vec<(ColumnPos, Start)> {
    let mut planner = GenerationPlanner::default();
    let mut ws = Workspace::new();
    match ctx.terrain.plan_inputs(ctx.structures.as_deref()) {
        Some(inputs) => ctx
            .structure_steps(rung)
            .and_then(|steps| planner.starts_now(&inputs, col, &steps, &mut ws))
            .unwrap_or_default(),
        None => Vec::new(),
    }
}
