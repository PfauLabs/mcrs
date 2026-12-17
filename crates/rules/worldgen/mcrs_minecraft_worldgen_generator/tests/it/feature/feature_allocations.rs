use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;
use mcrs_minecraft_worldgen_feature::placement::PlacementModifier;
use mcrs_minecraft_worldgen_feature::proto::PlacedFeature;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_generator_fixtures::column_plans::plan_alone;
use mcrs_minecraft_worldgen_generator_fixtures::trees::{
    CHECKPOINT, dimension_over, tree_dimension, tree_tables,
};
use mcrs_minecraft_worldgen_staging::{
    ColumnBlocks, PlaceBuffers, StagingStore, region_column, run_region,
};
use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker, fill_pooled};
use mcrs_test_alloc::{CountingAllocator, allocations};
use mcrs_voxel::ColumnPos;

use crate::fault::{Checked, Fault, OrFault};
use crate::feature::trees::tag_states;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn fallen_oaks() -> Checked<DimensionWorldgen> {
    let mut tables = tree_tables("minecraft:plains", "minecraft:fallen_oak_tree");
    let placement: Vec<PlacementModifier> = serde_json::from_str(
        r#"[{"type":"minecraft:count","count":8},
            {"type":"minecraft:in_square"},
            {"type":"minecraft:heightmap","heightmap":"OCEAN_FLOOR"},
            {"type":"minecraft:block_predicate_filter",
             "predicate":{"type":"minecraft:would_survive",
                          "state":"minecraft:oak_sapling"}}]"#,
    )?;
    let slot = tables
        .features
        .steps
        .get_mut(0)
        .and_then(|step| step.get_mut(0))
        .or_fault("the tree tables place one feature")?;
    let feature = slot.placed.feature.clone();
    *slot = Arc::new(CompiledPlacedFeature {
        id: Some(ResourceLocationBuf::read("minecraft:fallen_oak_tree")?),
        placed: PlacedFeature { feature, placement },
    });
    Ok(dimension_over("minecraft:plains", Arc::new(tables), 4242).0)
}

fn states_of(name: &str, keep: impl Fn(u16) -> bool) -> Checked<FixedBitSet> {
    let entry = blocks()
        .0
        .block(name)
        .or_fault(format!("{name} is not a block"))?;
    let base = entry.base_state_id.number();
    let mut mask = FixedBitSet::with_capacity(blocks().0.state_count());
    for state in (base..base + entry.state_count).filter(|&state| keep(state)) {
        mask.insert(usize::from(state));
    }
    Ok(mask)
}

fn warm_allocations(ctx: &DimensionWorldgen, marker: &FixedBitSet) -> Checked<usize> {
    let centre = ColumnPos::new(0, 0);
    let mut store = StagingStore::default();
    let mut column = ColumnBlocks::new(ctx.terrain.layout);
    let mut worker = FillWorker::default();
    let mut group = FillGroup::default();
    for slot in 0..9 {
        let col = region_column(centre, slot);
        store.insert_filled(fill_pooled(
            &ctx.terrain,
            &ctx.structures,
            col,
            plan_alone(ctx, col),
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
    let marked = deltas
        .iter()
        .flat_map(|(_, delta)| &delta.writes)
        .any(|(_, state)| marker.contains(state.0 as usize));
    if !marked {
        return Err(Fault::new(
            "the pass placed no marker block, so nothing was under test",
        ));
    }
    Ok(allocated)
}

#[test]
fn the_feature_pass_allocates_nothing_once_its_buffers_are_warm() -> Checked {
    let (biome, placed) = CHECKPOINT
        .iter()
        .find(|(biome, _)| *biome == "minecraft:forest")
        .or_fault("the forest is a checkpoint")?;
    let oak_log = blocks()
        .0
        .default_state("minecraft:oak_log")
        .or_fault("the oak log is a block")?
        .number();
    let cases = [
        (
            "forest trees",
            tree_dimension(biome, placed, 4242).0,
            tag_states("minecraft:logs")?,
        ),
        (
            "a fallen oak",
            fallen_oaks()?,
            states_of("minecraft:oak_log", |state| state != oak_log)?,
        ),
        (
            "pale oaks and their moss patch",
            tree_dimension(
                "minecraft:pale_garden",
                "minecraft:pale_garden_vegetation",
                4242,
            )
            .0,
            states_of("minecraft:pale_moss_block", |_| true)?,
        ),
    ];
    let mut counts = Vec::new();
    for (case, ctx, marker) in &cases {
        let allocated = warm_allocations(ctx, marker)
            .map_err(|error| Fault::new(format!("{case}: {error:?}")))?;
        counts.push((*case, allocated));
    }
    assert!(
        counts.iter().all(|(_, allocated)| *allocated == 0),
        "the warm feature pass allocated: {counts:?}"
    );
    Ok(())
}
