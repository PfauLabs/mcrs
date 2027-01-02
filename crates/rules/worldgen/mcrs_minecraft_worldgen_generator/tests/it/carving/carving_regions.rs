use crate::fault::Checked;
use crate::fault::Fault;
use crate::fault::OrFault;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_worldgen_terrain::{FillGroup, FillWorker};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use mcrs_minecraft_biome::climate::ParameterPoint;
use mcrs_minecraft_biome::parameter_list::Preset;
use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};
use mcrs_minecraft_value_provider::{FloatProvider, HeightContext};
use mcrs_minecraft_worldgen_carver::config::CarverConfig;
use mcrs_minecraft_worldgen_carver::mask::CarvingMask;
use mcrs_minecraft_worldgen_carver::water::WaterMask;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
use mcrs_minecraft_worldgen_corpus_fixtures::support::carvers_of;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_generator_fixtures::surface::fill_context;
use mcrs_minecraft_worldgen_generator_fixtures::surface::overworld_biome_registry;
use mcrs_minecraft_worldgen_generator_fixtures::surface::overworld_material_router;
use mcrs_minecraft_worldgen_seed_map::extent;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{
    CarverBiomeTable, CarverRegionPos, ColumnSpan, ModernCarverBlockIds, carve_sources,
    whole_climate_space,
};
use mcrs_minecraft_worldgen_terrain::{
    ColumnCarving, ColumnPlan, GenerationPlanner, PlanBuffers, PlanCarving, PlanInputs, PlanJob,
    PlanKey,
};
use mcrs_minecraft_worldgen_terrain::{ColumnGenerator, fill_pooled};

fn table(preset: Preset) -> Checked<CarverBiomeTable> {
    let list = preset.parameter_list();
    for &biome in list.values() {
        carvers_of(biome)?;
    }
    Ok(CarverBiomeTable::from_climate(list, |biome| {
        carvers_of(biome).unwrap_or_default()
    }))
}

fn inputs<'a>(
    router: &'a NoiseRouter,
    carving: PlanCarving<'a>,
    height: HeightContext,
) -> PlanInputs<'a> {
    PlanInputs {
        router,
        world_seed: router.world_seed as i64,
        height,
        carving,
        structures: None,
    }
}

pub(crate) fn planned_mask(
    planner: &mut GenerationPlanner,
    router: &NoiseRouter,
    table: &CarverBiomeTable,
    height: HeightContext,
    (x, z): (i32, i32),
) -> Checked<CarvingMask> {
    let inputs = inputs(router, PlanCarving::Regions(table), height);
    match planner
        .plan_now(&inputs, ColumnPos::new(x, z), &mut PlanBuffers::default())
        .map(|plan| plan.carving)
    {
        Some(ColumnCarving::Mask(mask)) => Ok(mask),
        _ => Err(Fault::new(format!(
            "a modern table plans a mask for column ({x}, {z})"
        ))),
    }
}

fn per_column(
    router: &NoiseRouter,
    table: &CarverBiomeTable,
    height: HeightContext,
    (x, z): (i32, i32),
) -> Checked<CarvingMask> {
    let inputs = inputs(router, PlanCarving::Windows(table), height);
    let Some(ColumnCarving::Window(window)) = GenerationPlanner::default()
        .plan_now(&inputs, ColumnPos::new(x, z), &mut PlanBuffers::default())
        .map(|plan| plan.carving)
    else {
        return Err(Fault::new("a window plan carries a source window"));
    };
    let beta_ran = Cell::new(false);
    let mask = carve_sources(
        || {
            beta_ran.set(true);
            WaterMask::default()
        },
        x,
        z,
        router.world_seed as i64,
        table,
        &window,
        height,
    );
    if beta_ran.get() {
        return Err(Fault::new("no Beta carver runs in a modern dimension"));
    }
    Ok(mask)
}

fn square(x: i32, z: i32, width: i32) -> Vec<(i32, i32)> {
    (x..x + width)
        .flat_map(|x| (z..z + width).map(move |z| (x, z)))
        .collect()
}

fn land() -> Checked<NoiseRouter> {
    Ok(build_settings_router("overworld", 12345)?.router)
}

#[test]
fn a_region_is_keyed_by_floor_and_reach_built_once_and_evicted_out_of_reach() -> Checked {
    let router = land()?;
    a_source_past_a_columns_reach_does_not_carve_it_through_a_shared_region(&router)?;
    a_region_asked_for_by_each_of_its_columns_is_built_once(&router)?;
    retain_drops_the_regions_no_wanted_column_reaches(&router)?;
    a_reset_planner_carves_another_seed_like_a_fresh_one(
        &router,
        &build_settings_router("overworld", 845)?.router,
    )?;
    a_reset_planner_carves_another_height_like_a_fresh_one(&router)?;
    a_job_of_an_old_context_keeps_the_new_pending_request(&router)
}

fn long_canyon_table() -> Checked<CarverBiomeTable> {
    let mut canyon: CarverConfig =
        mcrs_minecraft_worldgen_fixtures::read("carver", &rl!("minecraft:canyon").to_buf());
    let CarverConfig::Canyon {
        probability, shape, ..
    } = &mut canyon
    else {
        return Err(Fault::new("the shipped canyon is a canyon"));
    };
    *probability = 1.0;
    shape.distance_factor = FloatProvider::Constant(5.0);
    let entries: Vec<(ParameterPoint, String)> =
        vec![(whole_climate_space(), "minecraft:plains".to_owned())];
    Ok(CarverBiomeTable::from_entries(entries, move |_| {
        Arc::from([canyon.clone()])
    })?)
}

fn a_source_past_a_columns_reach_does_not_carve_it_through_a_shared_region(
    router: &NoiseRouter,
) -> Checked {
    let height = extent(router);
    let table = long_canyon_table()?;
    let mut planner = GenerationPlanner::default();

    let mut carved = 0;
    for (x, z) in square(0, 0, 4) {
        let slot = planned_mask(&mut planner, router, &table, height, (x, z))?;
        let expected = per_column(router, &table, height, (x, z))?;
        assert!(
            slot == expected,
            "column ({x}, {z}) was carved by a source outside its own source radius"
        );
        let mut any = false;
        expected.visit(|_, _, _, _| any = true);
        carved += usize::from(any);
    }
    assert!(carved > 0, "the canyons carved nothing");
    Ok(())
}

fn a_region_asked_for_by_each_of_its_columns_is_built_once(router: &NoiseRouter) -> Checked {
    let height = extent(router);
    let shared = table(Preset::Overworld)?;
    let inputs = inputs(router, PlanCarving::Regions(&shared), height);
    let mut columns = square(0, 0, 2);
    columns.extend([(-1, 0), (-2, 1), (0, -1)]);
    let mut planner = GenerationPlanner::default();
    let mut buffers = PlanBuffers::default();
    let mut plans = HashMap::new();
    let mut regions = Vec::new();
    while plans.len() < columns.len() {
        let mut jobs = Vec::new();
        for &(x, z) in &columns {
            if let Some(plan) = planner.fill(
                &inputs,
                ColumnPos::new(x, z),
                ColumnSpan::around(ColumnPos::new(x, z), 0),
                &mut jobs,
            ) {
                plans.insert((x, z), plan);
            }
        }
        assert!(
            !jobs.is_empty() || plans.len() == columns.len(),
            "planning stalled with {} of {} columns planned",
            plans.len(),
            columns.len()
        );
        regions.extend(jobs.iter().filter_map(|job| match job.key() {
            PlanKey::Region(region) => Some((region.x, region.z)),
            _ => None,
        }));
        for job in jobs {
            planner.accept(job.run(&inputs, &mut buffers));
        }
    }

    regions.sort_unstable();
    assert_eq!(regions, [(-1, 0), (0, -1), (0, 0)]);
    let mut carved = 0;
    for (column, plan) in &plans {
        let ColumnCarving::Mask(mask) = &plan.carving else {
            return Err(Fault::new(format!("column {column:?} has no mask")));
        };
        assert!(
            *mask == per_column(router, &shared, height, *column)?,
            "column {column:?}"
        );
        let mut any = false;
        mask.visit(|_, _, _, _| any = true);
        carved += usize::from(any);
    }
    assert!(carved > 0, "every column compared was empty");
    Ok(())
}

fn retain_drops_the_regions_no_wanted_column_reaches(router: &NoiseRouter) -> Checked {
    let height = extent(router);
    let kept = table(Preset::Overworld)?;
    let inputs = inputs(router, PlanCarving::Regions(&kept), height);
    let mut planner = GenerationPlanner::default();
    let mut buffers = PlanBuffers::default();
    for region in 0..4 {
        planner.plan_now(&inputs, ColumnPos::new(region * 2, 0), &mut buffers);
    }
    let held = planner.held();

    planner.retain(&inputs, [ColumnPos::new(0, 0)], 0);
    assert!(planner.held() < held);

    let mut jobs = Vec::new();
    assert!(
        planner
            .fill(
                &inputs,
                ColumnPos::new(1, 1),
                ColumnSpan::around(ColumnPos::new(1, 1), 0),
                &mut jobs
            )
            .is_some(),
        "a region a wanted column reaches is held"
    );
    assert!(jobs.is_empty());

    assert!(
        planner
            .fill(
                &inputs,
                ColumnPos::new(6, 0),
                ColumnSpan::around(ColumnPos::new(6, 0), 0),
                &mut jobs
            )
            .is_none()
    );
    let keys: Vec<_> = jobs
        .iter()
        .map(mcrs_minecraft_worldgen_terrain::PlanJob::key)
        .collect();
    assert_eq!(
        keys,
        [PlanKey::Region(CarverRegionPos { x: 3, z: 0 })],
        "an evicted region is built again from the source tiles still held"
    );
    Ok(())
}

fn a_reset_planner_carves_another_seed_like_a_fresh_one(
    first: &NoiseRouter,
    second: &NoiseRouter,
) -> Checked {
    let table = table(Preset::Overworld)?;
    let mut planner = GenerationPlanner::default();
    for router in [first, second, first] {
        planner.reset();
        let seed = router.world_seed;
        let height = extent(router);
        for (x, z) in square(0, 0, 2) {
            let slot = planned_mask(&mut planner, router, &table, height, (x, z))?;
            let expected = per_column(router, &table, height, (x, z))?;
            assert!(slot == expected, "seed {seed} column ({x}, {z})");
        }
    }
    let mut differing = 0;
    for column in square(0, 0, 2) {
        let a = per_column(first, &table, extent(first), column)?;
        let b = per_column(second, &table, extent(second), column)?;
        differing += usize::from(a != b);
    }
    assert!(differing > 0, "the two seeds carve the same columns alike");
    Ok(())
}

fn a_reset_planner_carves_another_height_like_a_fresh_one(router: &NoiseRouter) -> Checked {
    let tall = extent(router);
    let short = HeightContext {
        min_y: 0,
        depth: 256,
        sea_level: 63,
    };
    let table = table(Preset::Overworld)?;
    let mut planner = GenerationPlanner::default();
    for height in [tall, short, tall] {
        planner.reset();
        for (x, z) in square(0, 0, 2) {
            let slot = planned_mask(&mut planner, router, &table, height, (x, z))?;
            let expected = per_column(router, &table, height, (x, z))?;
            assert_eq!(slot.min_y(), expected.min_y());
            assert_eq!(slot.max_y(), expected.max_y());
            assert!(slot == expected, "{height:?} column ({x}, {z})");
        }
    }
    Ok(())
}

fn a_job_of_an_old_context_keeps_the_new_pending_request(router: &NoiseRouter) -> Checked {
    let shared = table(Preset::Overworld)?;
    let inputs = inputs(router, PlanCarving::Regions(&shared), extent(router));
    let column = ColumnPos::new(0, 0);
    let mut planner = GenerationPlanner::default();
    let mut old = Vec::new();
    assert!(
        planner
            .fill(&inputs, column, ColumnSpan::around(column, 0), &mut old)
            .is_none()
    );
    planner.reset();
    let mut new = Vec::new();
    assert!(
        planner
            .fill(&inputs, column, ColumnSpan::around(column, 0), &mut new)
            .is_none()
    );
    let keys = |jobs: &[PlanJob]| jobs.iter().map(PlanJob::key).collect::<Vec<_>>();
    assert!(
        !old.is_empty() && keys(&old) == keys(&new),
        "both contexts ask for the same source tiles"
    );
    for job in &old {
        planner.abandon(job.ticket());
    }
    let mut again = Vec::new();
    assert!(
        planner
            .fill(&inputs, column, ColumnSpan::around(column, 0), &mut again)
            .is_none()
    );
    assert!(
        again.is_empty(),
        "a job abandoned in the old context dropped a request of the new one"
    );
    Ok(())
}

fn overworld_context(seed: u64) -> Checked<DimensionWorldgen> {
    let (registry, ids) = overworld_biome_registry();
    let (terrain, material) = overworld_material_router(seed, &ids);
    let source = BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(
            Preset::Overworld.name(),
        ),
    ));
    let mut context = fill_context(terrain, material, registry, source);
    let bedrock = corpus()
        .id_of("minecraft:bedrock")
        .or_fault("the corpus holds bedrock")?;
    if let ColumnGenerator::Modern { carver_blocks, .. } = &mut context.terrain.program.generator {
        *carver_blocks = ModernCarverBlockIds::resolve(corpus(), [bedrock]);
    }
    Ok(context)
}

fn fill(context: &DimensionWorldgen, (x, z): (i32, i32), plan: ColumnPlan) -> Checked<Vec<u16>> {
    let mut scratch = FillWorker::default();
    let mut group = FillGroup::default();
    let mut column = ColumnBlocks::new(context.terrain.layout);
    let snapshot = fill_pooled(
        &context.terrain,
        &context.structures,
        ColumnPos::new(x, z),
        plan,
        &mut group,
        &mut column,
        &mut scratch,
    )?;
    let mut blocks = Vec::new();
    for section in &snapshot.sections {
        match section {
            Some((palette, _)) => palette.0.for_each(|state| blocks.push(state.0)),
            None => blocks.push(u16::MAX),
        }
    }
    Ok(blocks)
}

#[derive(Clone, Copy)]
enum Masks {
    Regions,
    PerColumn,
}

fn generate(
    context: &DimensionWorldgen,
    table: &CarverBiomeTable,
    masks: Masks,
    order: &[(i32, i32)],
    threads: usize,
) -> Checked<HashMap<(i32, i32), Vec<u16>>> {
    let inputs = PlanInputs {
        carving: PlanCarving::Regions(table),
        ..context.terrain.plan_inputs(&context.structures)
    };
    let mut planner = GenerationPlanner::default();
    let mut buffers = PlanBuffers::default();
    let planned: Checked<Vec<_>> = order
        .iter()
        .map(|&(x, z)| {
            let mut plan = planner
                .plan_now(&inputs, ColumnPos::new(x, z), &mut buffers)
                .or_fault("a column is planned")?;
            if let Masks::PerColumn = masks {
                plan.carving =
                    ColumnCarving::Mask(per_column(inputs.router, table, inputs.height, (x, z))?);
            }
            Ok(((x, z), plan))
        })
        .collect();
    let mut plans = planned?;
    let chunk = plans.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        while !plans.is_empty() {
            let share = plans.split_off(plans.len().saturating_sub(chunk));
            workers.push(scope.spawn(move || -> Checked<Vec<_>> {
                let mut filled = Vec::new();
                for (column, plan) in share {
                    filled.push((column, fill(context, column, plan)?));
                }
                Ok(filled)
            }));
        }
        let mut generated = HashMap::new();
        for worker in workers {
            let filled = worker
                .join()
                .map_err(|_| Fault::new("a worker finished"))??;
            generated.extend(filled);
        }
        Ok(generated)
    })
}

#[derive(Clone, Copy)]
enum Order {
    Reversed,
    Strided,
}

type Configuration = (Order, usize);

fn assert_blocks_independent_of_region_order_and_cache(
    seed: u64,
    surfaced: bool,
    columns: &[(i32, i32)],
    configurations: &[Configuration],
) -> Checked {
    let mut reversed = columns.to_vec();
    reversed.reverse();
    let strided: Option<Vec<_>> = (0..columns.len())
        .map(|index| columns.get((index * 7) % columns.len()).copied())
        .collect();
    let strided = strided.or_fault("the stride stays inside the columns")?;
    assert_eq!(
        strided
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        columns.len(),
        "the stride visits each column once"
    );

    let mut context = overworld_context(seed)?;
    if !surfaced {
        context.terrain.material = None;
    }
    let table = table(Preset::Overworld)?;
    let expected = generate(&context, &table, Masks::PerColumn, columns, 1)?;
    assert!(
        expected.values().any(|blocks| blocks.contains(&0)),
        "the baseline generated no air at all"
    );

    for &(order, threads) in configurations {
        let order = match order {
            Order::Reversed => &reversed,
            Order::Strided => &strided,
        };
        let got = generate(&context, &table, Masks::Regions, order, threads)?;
        for column in columns {
            let (Some(got_blocks), Some(expected_blocks)) = (got.get(column), expected.get(column))
            else {
                return Err(Fault::new(format!("column {column:?} was generated")));
            };
            assert!(
                got_blocks == expected_blocks,
                "seed {seed} surfaced {surfaced}: column {column:?} differs on {threads} \
                 thread(s)"
            );
        }
    }
    Ok(())
}

#[test]
fn a_columns_blocks_do_not_depend_on_the_region_the_order_or_the_cache() -> Checked {
    assert_blocks_independent_of_region_order_and_cache(
        12345,
        true,
        &square(-2, -2, 3),
        &[(Order::Strided, 1), (Order::Reversed, 4)],
    )
}
