use mcrs_minecraft_worldgen_generator_fixtures::column_plans::plan_alone;
use mcrs_minecraft_worldgen_generator_fixtures::trees::{CHECKPOINT, tree_dimension};
use mcrs_minecraft_worldgen_staging::{
    ColumnBlocks, PlaceBuffers, StagingStore, region_column, run_region,
};
use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker, fill_pooled};
use mcrs_test_alloc::{CountingAllocator, allocations};
use mcrs_voxel::ColumnPos;

use crate::fault::{Checked, OrFault};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[test]
fn the_feature_pass_allocates_nothing_once_its_buffers_are_warm() -> Checked {
    let (biome, placed) = CHECKPOINT
        .iter()
        .find(|(biome, _)| *biome == "minecraft:forest")
        .or_fault("the forest is a checkpoint")?;
    let (ctx, _) = tree_dimension(biome, placed, 4242);
    let centre = ColumnPos::new(0, 0);
    let mut store = StagingStore::default();
    let mut column = ColumnBlocks::new(&[]);
    let mut worker = FillWorker::default();
    let mut group = FillGroup::default();
    for slot in 0..9 {
        let col = region_column(centre, slot);
        store.insert_filled(fill_pooled(
            &ctx.terrain,
            &ctx.structures,
            col,
            plan_alone(&ctx, col),
            &mut group,
            &mut column,
            &mut worker,
        )?);
    }
    let region = store.region(centre, 0).or_fault("the region is filled")?;
    let inputs = ctx.terrain.region_inputs();
    let mut buffers = PlaceBuffers::default();
    let mut decorate = |allocated: &mut usize| {
        run_region(
            &inputs,
            ctx.decoration.survive_rules(),
            ctx.decoration.world_states(),
            &region,
            &mut column,
            &mut buffers,
            |region, feature| {
                let before = allocations();
                ctx.decoration.run(region, 0, &[], feature);
                *allocated = allocations() - before;
            },
        )
    };
    let mut warming = 0;
    decorate(&mut warming);
    let mut allocated = usize::MAX;
    let deltas = decorate(&mut allocated);
    assert!(
        deltas.iter().any(|(_, delta)| !delta.writes.is_empty()),
        "the pass wrote nothing, so nothing was under test"
    );
    assert_eq!(allocated, 0, "the warm feature pass allocated");
    Ok(())
}
