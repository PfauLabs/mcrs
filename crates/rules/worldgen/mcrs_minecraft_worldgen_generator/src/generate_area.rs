use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::sync::Arc;

use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_seed_map::StructureIndex;

use crate::stages::FeatureDecoration;
use mcrs_minecraft_worldgen_staging::{
    ColumnBlocks, FilledSnapshot, PlaceBuffers, StagingStore, ladder_reach, merge_column,
    run_region,
};
use mcrs_minecraft_worldgen_terrain::{
    ColumnFillError, FillGroup, FillWorker, GenerationPlanner, PlanBuffers, TerrainContext,
    fill_pooled,
};

pub fn generate_area(
    terrain: &TerrainContext,
    index: Option<&StructureIndex>,
    decoration: &FeatureDecoration,
    min: ColumnPos,
    max: ColumnPos,
) -> Result<BTreeMap<ColumnPos, FilledSnapshot>, ColumnFillError> {
    if min.x > max.x || min.z > max.z {
        return Ok(BTreeMap::new());
    }
    let mut store = StagingStore::default();
    let rungs = decoration.rung_count();
    let region_inputs = terrain.region_inputs();
    let mut worker = FillWorker::default();
    let mut plan_buffers = PlanBuffers::default();
    let mut place_buffers = PlaceBuffers::default();
    let mut fill_group = FillGroup::default();
    let mut column = ColumnBlocks::new(&[]);
    let mut planner = GenerationPlanner::default();
    let inputs = terrain.plan_inputs(index);
    for col in Bounds::around(min, max, ladder_reach(rungs)).columns() {
        let Some(plan) = planner.plan_now(&inputs, col, &mut plan_buffers) else {
            continue;
        };
        let snapshot = fill_pooled(
            terrain,
            index,
            col,
            plan,
            &mut fill_group,
            &mut column,
            &mut worker,
        )?;
        store.insert_filled(snapshot);
    }
    let mut kept = ladder_reach(rungs);
    for rung in 0..rungs {
        let reach = ladder_reach(rungs.saturating_sub(rung).saturating_sub(1));
        for col in Bounds::around(min, max, reach.saturating_add(1)).columns() {
            let Some(region) = store.region(col, rung) else {
                continue;
            };
            let starts = match decoration.structure_steps(rung) {
                Some(steps) => planner
                    .starts_now(&inputs, col, &steps, &mut plan_buffers)
                    .unwrap_or_default(),
                None => Vec::new(),
            };
            for (target, delta) in run_region(
                &region_inputs,
                decoration.survive_rules(),
                decoration.world_states(),
                &region,
                &mut column,
                &mut place_buffers,
                |region, feature| decoration.run(region, rung, &starts, feature),
            ) {
                store.push_delta(col, rung, target, delta);
            }
        }
        for col in Bounds::around(min, max, reach).columns() {
            let deltas = store.deltas(col, rung);
            let Some(base) = store.base(col, rung).cloned() else {
                continue;
            };
            store.release_base(col, rung);
            let merged = merge_column(
                Arc::unwrap_or_clone(base),
                &deltas,
                &terrain.predicates,
                &decoration.world_states().has_block_entity,
            );
            store.insert_staged(col, rung, Arc::new(merged));
        }
        let merged = Bounds::around(min, max, reach);
        for col in Bounds::around(min, max, kept).columns() {
            if merged.contains(col) {
                store.release_merged_below(col, rung);
            } else {
                store.forget(col);
            }
        }
        kept = reach;
    }
    Ok(Bounds::around(min, max, 0)
        .columns()
        .filter_map(|col| Some((col, Arc::unwrap_or_clone(store.take_merged(col)?))))
        .collect())
}

struct Bounds {
    x: RangeInclusive<i32>,
    z: RangeInclusive<i32>,
}

impl Bounds {
    fn around(min: ColumnPos, max: ColumnPos, margin: i32) -> Self {
        Bounds {
            x: min.x.saturating_sub(margin)..=max.x.saturating_add(margin),
            z: min.z.saturating_sub(margin)..=max.z.saturating_add(margin),
        }
    }

    fn contains(&self, col: ColumnPos) -> bool {
        self.x.contains(&col.x) && self.z.contains(&col.z)
    }

    fn columns(&self) -> impl Iterator<Item = ColumnPos> + use<> {
        let zs = self.z.clone();
        self.x
            .clone()
            .flat_map(move |x| zs.clone().map(move |z| ColumnPos::new(x, z)))
    }
}
