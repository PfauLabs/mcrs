use std::cell::Cell;
use std::rc::Rc;

use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_volume::BoxVolume;
use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses, FeatureBuffers, Site};
use mcrs_voxel::BlockPos;

use super::counting_rng::CountingRng;
use crate::fault::Checked;
use mcrs_minecraft_worldgen_generator::{BetaOreBlockIds, place_all_ores};

fn stone_volume(stone: VoxelId) -> BoxRegion {
    BoxRegion::new(
        BlockPos::new(-16, 0, -16),
        BlockPos::new(31, 127, 31),
        stone,
    )
}

fn placed(volume: &BoxVolume, stone: VoxelId) -> Vec<((i32, i32), VoxelId)> {
    volume
        .iter()
        .map(|(at, state)| (at, VoxelId(state.number())))
        .filter(|(_, state)| *state != stone)
        .map(|(at, state)| ((at.x.div_euclid(16), at.z.div_euclid(16)), state))
        .collect()
}

fn populate_seed(chunk_x: i32, chunk_z: i32, world_seed: i64) -> i64 {
    let mut s = LegacyRandom::new(world_seed as u64);
    let i1 = s.next_java_long() / 2 * 2 + 1;
    let j1 = s.next_java_long() / 2 * 2 + 1;
    i64::from(chunk_x)
        .wrapping_mul(i1)
        .wrapping_add(i64::from(chunk_z).wrapping_mul(j1))
        ^ world_seed
}

const ORE_DRAW_COUNT_CHUNK_0_0_SEED_12345: u64 = 3737;

const ORE_BLOCKS_CHUNK_0_0_SEED_12345: (usize, usize) = (964, 2580);

fn drive(seed: i64, ids: &BetaOreBlockIds) -> Checked<(BoxRegion, u64)> {
    let draws = Rc::new(Cell::new(0u64));
    let mut rng = CountingRng::new(seed as u64, draws.clone());
    let mut volume = stone_volume(ids.stone.number().into());
    let states = volume.world.clone();
    let mut denied = DeniedAccesses::default();
    place_all_ores(
        &mut Site {
            volume: &mut volume,
            states: &states,
            denied: &mut denied,
            rng: &mut rng,
        },
        0,
        0,
        ids,
    );
    Ok((volume, draws.get()))
}

#[test]
fn veins_cross_the_column_border_on_the_pinned_draw_count() -> Checked {
    let ids = BetaOreBlockIds::resolve(mcrs_minecraft_registry_fixtures::corpus());
    let (volume, draws) = drive(populate_seed(0, 0, 12345), &ids)?;
    assert_eq!(draws, ORE_DRAW_COUNT_CHUNK_0_0_SEED_12345);
    let placed = placed(&volume.blocks, ids.stone.number().into());

    let own = placed.iter().filter(|(col, _)| *col == (0, 0)).count();
    let crossed = placed.len() - own;

    assert_eq!((own, crossed), ORE_BLOCKS_CHUNK_0_0_SEED_12345);

    for (col, _) in &placed {
        assert!(
            (-1..=1).contains(&col.0) && (-1..=1).contains(&col.1),
            "a write reached column {col:?}"
        );
    }

    for state in [
        ids.dirt,
        ids.gravel,
        ids.coal,
        ids.iron,
        ids.gold,
        ids.redstone,
        ids.diamond,
        ids.lapis,
    ] {
        assert!(
            placed.iter().any(|(_, got)| *got == state.number().into()),
            "no block of {state:?} was placed"
        );
    }
    Ok(())
}

#[test]
fn the_region_takes_the_veins_the_box_takes() {
    use mcrs_voxel::ColumnPos;

    use mcrs_minecraft_worldgen_generator::beta_ores::apply_beta_ores_in;
    use mcrs_minecraft_worldgen_staging::ColumnBlocks;
    use mcrs_minecraft_worldgen_staging::ColumnRegion;

    let ctx = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context(
        mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router().unwrap(),
    );
    let ids = BetaOreBlockIds::resolve(mcrs_minecraft_registry_fixtures::corpus());
    let stone = VoxelId(ids.stone.number());
    let center = ColumnPos::new(0, 0);
    let snapshots =
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::region_of(center, |col| {
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot(
                col,
                &ctx.terrain.y_sections,
                |section_y| (0..8).contains(&section_y).then_some(stone),
                None,
            )
        });
    let mut column = ColumnBlocks::new(&ctx.terrain.y_sections);
    column.unpack(&snapshots[4].sections);
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let (_, registry) =
        mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source().unwrap();
    let program =
        mcrs_minecraft_worldgen_generator_fixtures::feature_programs::beta_populate_program(
            &registry, 12345,
        );
    let inputs = ctx
        .terrain
        .region_inputs()
        .expect("the context has a noise router");
    let decoration = ctx.with_program(std::sync::Arc::new(program));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut column,
        &inputs,
        &decoration,
        &mut cubes,
        &mut biome,
    );
    let mut denied = DeniedAccesses::default();
    apply_beta_ores_in(
        &mut Site {
            volume: &mut region,
            states: mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
            denied: &mut denied,
            rng: &mut LegacyRandom::new(0),
        },
        center.x,
        center.z,
        12345,
        &ids,
    );

    let mut counts = (0, 0);
    for (col, delta) in region.finish() {
        if col == center {
            counts.0 += delta.writes.len();
        } else {
            counts.1 += delta.writes.len();
        }
    }
    assert_eq!(counts, ORE_BLOCKS_CHUNK_0_0_SEED_12345);
}

#[test]
fn the_populate_feature_is_the_populate_step() {
    use std::sync::Arc;

    use mcrs_voxel::ColumnPos;

    use mcrs_minecraft_worldgen_generator::beta_ores::apply_beta_ores_in;
    use mcrs_minecraft_worldgen_generator::stages::FeatureDecoration;
    use mcrs_minecraft_worldgen_staging::ColumnBlocks;
    use mcrs_minecraft_worldgen_staging::{ColumnRegion, Decoration};

    let terrain = mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router().unwrap();
    let seed = terrain.router.world_seed as i64;
    let (_, registry) =
        mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source().unwrap();
    let program = Arc::new(
        mcrs_minecraft_worldgen_generator_fixtures::feature_programs::beta_populate_program(
            &registry, seed,
        ),
    );
    let ctx = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::fill_context_with(
        terrain,
        Some(program),
    );
    let stone: VoxelId = mcrs_minecraft_registry_fixtures::corpus()
        .default_state("minecraft:stone")
        .unwrap()
        .number()
        .into();
    let center = ColumnPos::new(3, -2);
    let snapshots =
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::region_of(center, |col| {
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot(
                col,
                &ctx.terrain.y_sections,
                |section_y| (0..8).contains(&section_y).then_some(stone),
                None,
            )
        });

    let inputs = ctx
        .terrain
        .region_inputs()
        .expect("the context has a noise router");
    let writes = |populate: &dyn Fn(&mut ColumnRegion<'_, FeatureDecoration>)| {
        let mut column = ColumnBlocks::new(&ctx.terrain.y_sections);
        column.unpack(&snapshots[4].sections);
        let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
        let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
        let mut region = ColumnRegion::new(
            &snapshots,
            &mut column,
            &inputs,
            &ctx.decoration,
            &mut cubes,
            &mut biome,
        );
        populate(&mut region);
        region
            .finish()
            .into_iter()
            .map(|(col, delta)| (col, delta.writes))
            .collect::<Vec<_>>()
    };
    let ids = BetaOreBlockIds::resolve(mcrs_minecraft_registry_fixtures::corpus());
    let through_program = writes(&|region| {
        ctx.decoration
            .run(region, 0, &[], &mut FeatureBuffers::default());
    });
    let direct = writes(&|region| {
        let mut denied = DeniedAccesses::default();
        apply_beta_ores_in(
            &mut Site {
                volume: region,
                states: &ctx.decoration.features.as_ref().unwrap().world,
                denied: &mut denied,
                rng: &mut LegacyRandom::new(0),
            },
            center.x,
            center.z,
            seed,
            &ids,
        );
    });

    assert!(
        direct.iter().map(|(_, writes)| writes.len()).sum::<usize>() > 0,
        "the populate step wrote nothing"
    );
    assert_eq!(through_program, direct);
}
