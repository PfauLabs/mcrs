use crate::fault::{Checked, OrFault};
use std::sync::Arc;

use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_volume::{Access, BlockVolume, BlockVolumeMut, Denied, Unavailable, Volume};
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site, WorldGenVolume};
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::ColumnPos;
use mcrs_voxel::SectionPos;

use mcrs_minecraft_biome::quart_pos::QuartPos;
use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed, upscale_at};
use mcrs_minecraft_heightmap::{build_column_heightmaps, heightmap_predicates};
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::corpus_state_of;
use mcrs_minecraft_registry_fixtures::{block_tags, blocks};
use mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source;
use mcrs_minecraft_worldgen_corpus_fixtures::support::{build_beta_router, build_settings_router};
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;
use mcrs_minecraft_worldgen_generator::stages::FeatureDecoration;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::beta_populate_program;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::bare_fill_context;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::region_of;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::with_program;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::{parameter_list_id, preset_tables};
use mcrs_minecraft_worldgen_seed_map::{BiomeBuffers, ColumnBiomes, column_biome_palettes};
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_staging::ColumnRegion;
use mcrs_minecraft_worldgen_staging::RegionSnapshots;
use mcrs_minecraft_worldgen_staging::RingCubes;
use mcrs_minecraft_worldgen_staging::{RegionInputs, stored_biome};

const CENTRE: ColumnPos = ColumnPos { x: 0, z: 0 };
const Y_SECTIONS: [i32; 1] = [0];
const FAR_SECTIONS: [i32; 4] = [0, 1, 2, 3];

fn idle_program() -> Checked<FeatureProgram> {
    let (_, registry) = build_beta_biome_source()?;
    Ok(beta_populate_program(&registry, 0))
}

fn empty_region() -> Checked<RegionSnapshots> {
    let y_sections: Arc<[i32]> = Y_SECTIONS.as_slice().into();
    let predicates = heightmap_predicates(
        blocks(),
        block_tags().or_fault("the corpus has block tags")?,
    );
    Ok(region_of(CENTRE, |col| {
        let mut snapshot = flat_snapshot(col, &y_sections, |_| Some(world_states().air), None);
        snapshot.maps = build_column_heightmaps(&snapshot.sections, &y_sections, &predicates);
        snapshot
    }))
}

#[derive(Clone, Copy)]
struct FarRead {
    at: BlockPos,
    biome: u8,
}

struct FarReads {
    edge: FarRead,
    beneath: FarRead,
    end_row: Option<FarRead>,
}

fn far_reads(router: &NoiseRouter, biomes: &ColumnBiomes, y_sections: &[i32]) -> Checked<FarReads> {
    let zoom_seed = obfuscate_seed(router.world_seed as i64);
    let first = *y_sections.first().or_fault("the region has a section")?;
    let bottom = first * 16;
    let top = bottom + 16 * y_sections.len() as i32;
    let mut point = Workspace::new();
    let mut source = |quart: QuartPos| biomes.source_biome_at(router, &mut point, quart);
    let (mut edge, mut beneath, mut end_row) = (None, None, None);
    for x in 2..40 {
        let col = ColumnPos::new(x, -3);
        let (stored, _) = column_biome_palettes(
            router,
            biomes,
            None,
            col,
            y_sections,
            &mut FiddleCache::default(),
            &mut BiomeBuffers::default(),
        )?;
        let blocks = |ys: [i32; 2]| {
            (0..16).flat_map(move |z| {
                ys.into_iter().flat_map(move |y| {
                    (0..16).map(move |x| BlockPos::new(col.x * 16 + x, y, col.z * 16 + z))
                })
            })
        };
        let stored_at = |at: BlockPos| stored_biome(&stored, first, at.x, at.y, at.z);
        for at in blocks([bottom + 5, top - 6]) {
            let biome = stored_at(at);
            let naive = QuartPos::new(at.x >> 2, at.y >> 2, at.z >> 2);
            if edge.is_none() && biome != 0 && source(naive) != biome {
                edge = Some(FarRead { at, biome });
            }
            let below = BlockPos::new(at.x, bottom - 1 - (at.x & 31), at.z);
            let clamped = stored_at(below);
            if beneath.is_none() && upscale_at(zoom_seed, below, &mut source) != clamped {
                beneath = Some(FarRead {
                    at: below,
                    biome: clamped,
                });
            }
        }
        for at in blocks([bottom, top - 1]) {
            let biome = stored_at(at);
            if end_row.is_none() && upscale_at(zoom_seed, at, &mut source) != biome {
                end_row = Some(FarRead { at, biome });
            }
        }
        if let (Some(edge), Some(beneath), Some(end_row)) = (&edge, &beneath, &end_row) {
            return Ok(FarReads {
                edge: *edge,
                beneath: *beneath,
                end_row: Some(*end_row),
            });
        }
    }
    Ok(FarReads {
        edge: edge.or_fault("no column of the search holds a biome edge")?,
        beneath: beneath.or_fault("no read beneath the extent depends on the clamp")?,
        end_row,
    })
}

#[test]
fn fea_bnd_003_005_a_read_outside_the_area_gives_air_and_is_recorded() {
    use mcrs_minecraft_worldgen_feature::placer::{AccessKind, DeniedAccess};

    enum Read {
        Block,
        Biome,
        Height,
        HeightScan,
    }
    let cases = [
        ("FEA-BND-003 block", Read::Block, [0, 8, -17], 1),
        ("in the area", Read::Block, [31, 8, -16], 1),
        ("FEA-BND-007 biome", Read::Biome, [32, 4, 0], 1),
        (
            "a biome above the top in the area",
            Read::Biome,
            [0, 40, 0],
            1,
        ),
        ("FEA-BND-003 heightmap", Read::Height, [32, 0, 0], 2),
        ("a heightmap in the area", Read::Height, [31, 0, 0], 2),
        (
            "FEA-BND-003 heightmap scan",
            Read::HeightScan,
            [40, 0, 0],
            3,
        ),
    ];

    let snapshots = empty_region().unwrap();
    let mut blocks = ColumnBlocks::new(&Y_SECTIONS);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let program = idle_program().expect("the idle program builds");
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(program));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut blocks,
        &inputs,
        decoration.survive_rules(),
        decoration.world_states(),
        &mut cubes,
        &mut biome,
    );
    let mut denied = DeniedAccesses::default();
    let mut rng = WorldgenRandom::new(0);
    let mut site = Site {
        volume: &mut region,
        states: world_states(),
        denied: &mut denied,
        rng: &mut rng,
    };
    for (name, read, [x, y, z], recorded) in cases {
        let at = BlockPos::new(x, y, z);
        match read {
            Read::Block => assert_eq!(site.get(at), world_states().air, "{name} at {at}"),
            Read::Biome => {
                site.biome(at);
            }
            Read::Height => {
                let min_y = site.volume.extent().min_y;
                assert_eq!(
                    site.height(HeightmapName::MotionBlocking, x, z),
                    min_y,
                    "{name} at {at}"
                );
            }
            Read::HeightScan => {
                let floor = site.volume.extent().min_y + 1;
                let reaches = site.any_height_at_least(
                    HeightmapName::OceanFloorWg,
                    x..x + 8,
                    z..z + 1,
                    floor,
                );
                assert!(!reaches, "{name} at {at}");
            }
        }
        assert_eq!(site.denied.count(), recorded, "{name} at {at}");
    }
    let dirt = VoxelId::from(corpus().default_state("minecraft:dirt").unwrap().number());
    site.set(BlockPos::new(-33, 4, 0), dirt);
    assert_eq!(site.denied.count(), 4);
    assert_eq!(
        site.denied.first(),
        Some(DeniedAccess {
            at: BlockPos::new(0, 8, -17),
            kind: AccessKind::Read,
            why: Denied::Outside
        }),
        "FEA-BND-005 names the first read or write outside the area"
    );
    far_biome_reads_are_the_stored_biome_of_their_column(&snapshots, &inputs, &decoration).unwrap();
}

fn far_biome_reads_are_the_stored_biome_of_their_column(
    snapshots: &RegionSnapshots,
    inputs: &RegionInputs<'_>,
    decoration: &FeatureDecoration,
) -> Checked<()> {
    let beta = build_beta_router()?;
    let overworld = build_settings_router("overworld", 2)?;
    let (beta_source, _) = build_beta_biome_source()?;
    let table = preset_tables()
        .get(parameter_list_id("minecraft:overworld"))
        .or_fault("the overworld parameter list is a preset")?;
    let mut vertical = Vec::new();
    let sources = [
        (
            "Beta",
            &beta.router,
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::column_biomes(&beta_source),
        ),
        (
            "multi noise",
            &overworld.router,
            ColumnBiomes::MultiNoise(Arc::clone(table)),
        ),
    ];
    for (name, router, biomes) in &sources {
        let FarReads {
            edge,
            beneath,
            end_row,
        } = far_reads(router, biomes, &FAR_SECTIONS)?;
        let inputs = RegionInputs {
            biomes,
            router,
            zoom_seed: obfuscate_seed(router.world_seed as i64),
            y_sections: &FAR_SECTIONS,
            ..*inputs
        };
        let mut blocks = ColumnBlocks::new(&Y_SECTIONS);
        let mut cubes = RingCubes::default();
        let mut biome = BiomeBuffers::default();
        let mut region = ColumnRegion::new(
            snapshots,
            &mut blocks,
            &inputs,
            decoration.survive_rules(),
            decoration.world_states(),
            &mut cubes,
            &mut biome,
        );
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        let mut site = Site {
            volume: &mut region,
            states: world_states(),
            denied: &mut denied,
            rng: &mut rng,
        };
        let end_row = end_row
            .inspect(|_| vertical.push(*name))
            .map(|read| ("the end row of the extent", read));
        let reads = [("an edge", edge), ("beneath the extent", beneath)];
        for (case, read) in reads.into_iter().chain(end_row) {
            assert_eq!(
                site.biome(read.at),
                read.biome,
                "{name}, {case}: FEA-BND-007 reads the stored biome at {}",
                read.at
            );
        }
        assert_eq!(
            site.denied.count(),
            0,
            "{name}: FEA-BND-007 records no biome read"
        );
    }
    assert_eq!(
        vertical,
        ["multi noise"],
        "the multi noise source varies with depth, so the clamp of the quart rows decides its end rows"
    );
    Ok(())
}

#[test]
fn the_region_grants_its_corners_and_refuses_one_block_past_them() {
    let snapshots = empty_region().unwrap();
    let mut blocks = ColumnBlocks::new(&Y_SECTIONS);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let program = idle_program().expect("the idle program builds");
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(program));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut blocks,
        &inputs,
        decoration.survive_rules(),
        decoration.world_states(),
        &mut cubes,
        &mut biome,
    );
    let state = corpus().default_state("minecraft:stone").unwrap();
    let (bottom, top) = (0, 15);
    let corners: [((i32, i32), &[(i32, i32)]); 4] = [
        ((-16, -16), &[(-1, 0), (0, -1)]),
        ((31, 31), &[(1, 0), (0, 1)]),
        ((-1, 31), &[(0, 1)]),
        ((31, -1), &[(1, 0)]),
    ];
    for ((x, z), outward) in corners {
        for y in [bottom, top] {
            let at = BlockPos::new(x, y, z);
            assert_eq!(region.access(SectionPos::from(at)), Access::Write, "{at}");
            assert_eq!(region.set_block(at, state), Ok(BlockStateId::AIR), "{at}");
            assert_eq!(region.block(at), Ok(state), "{at}");
            let mut denied = DeniedAccesses::default();
            let mut rng = WorldgenRandom::new(0);
            let mut site = Site {
                volume: &mut region,
                states: world_states(),
                denied: &mut denied,
                rng: &mut rng,
            };
            site.set(at, VoxelId(state.number()));
            assert_eq!(site.get(at), VoxelId(state.number()), "{at}");
        }
        for &(dx, dz) in outward {
            let past = BlockPos::new(x + dx, bottom, z + dz);
            assert_eq!(
                region.access(SectionPos::from(past)),
                Access::Outside,
                "{past}"
            );
            assert_eq!(region.block(past), Err(Unavailable::Outside), "{past}");
        }
        for past in [
            BlockPos::new(x, bottom - 1, z),
            BlockPos::new(x, top + 1, z),
        ] {
            assert_eq!(
                region.access(SectionPos::from(past)),
                Access::Outside,
                "{past}"
            );
            assert_eq!(region.block(past), Err(Unavailable::Outside), "{past}");
            assert_eq!(
                region.set_block(past, state),
                Err(Denied::Outside),
                "{past}"
            );
        }
    }

    let mut written: Vec<_> = region
        .finish()
        .iter()
        .map(|(col, delta)| ((col.x, col.z), delta.writes.len()))
        .collect();
    written.sort_unstable();
    assert_eq!(
        written,
        vec![((-1, -1), 2), ((-1, 1), 2), ((1, -1), 2), ((1, 1), 2)]
    );
}

#[test]
fn a_rewrite_answers_the_earlier_write() {
    let stone = VoxelId::from(corpus().default_state("minecraft:stone").unwrap().number());
    let y_sections: Arc<[i32]> = Y_SECTIONS.as_slice().into();
    let snapshots = region_of(CENTRE, |col| {
        flat_snapshot(col, &y_sections, |_| Some(stone), None)
    });
    let mut blocks = ColumnBlocks::new(&Y_SECTIONS);
    blocks.unpack(&snapshots[4].sections);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let program = idle_program().expect("the idle program builds");
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(program));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut blocks,
        &inputs,
        decoration.survive_rules(),
        decoration.world_states(),
        &mut cubes,
        &mut biome,
    );
    let (first, second) = (
        corpus().default_state("minecraft:dirt").unwrap(),
        corpus().default_state("minecraft:gravel").unwrap(),
    );
    for at in [BlockPos::new(20, 4, -3), BlockPos::new(5, 4, 9)] {
        assert_eq!(
            region.set_block(at, first),
            Ok(corpus_state_of(stone).unwrap()),
            "{at}"
        );
        assert_eq!(region.set_block(at, second), Ok(first), "{at}");
        assert_eq!(region.block(at), Ok(second), "{at}");
    }
}

#[test]
fn fea_bnd_001_002_004_a_write_outside_the_extent_is_silent_and_one_outside_the_area_is_recorded() {
    use mcrs_minecraft_block_key::fluid_keys::Fluid;
    use mcrs_minecraft_scheduled_tick::{PendingTick, TickUrgency};
    use mcrs_minecraft_worldgen_feature::placer::{AccessKind, DeniedAccess};

    enum Write {
        Block,
        Tick,
    }
    let cases = [
        ("FEA-BND-001 top", Write::Block, [0, 16, 0], 0),
        ("FEA-BND-001 bottom", Write::Block, [20, -1, -3], 0),
        ("FEA-BND-002 top", Write::Tick, [-16, 16, 0], 0),
        ("FEA-BND-004 block", Write::Block, [32, 4, 0], 1),
        ("FEA-BND-004 tick", Write::Tick, [-33, 4, 0], 2),
    ];

    let stone = VoxelId::from(corpus().default_state("minecraft:stone").unwrap().number());
    let y_sections: Arc<[i32]> = Y_SECTIONS.as_slice().into();
    let snapshots = region_of(CENTRE, |col| {
        flat_snapshot(col, &y_sections, |_| Some(stone), None)
    });
    let mut blocks = ColumnBlocks::new(&Y_SECTIONS);
    blocks.unpack(&snapshots[4].sections);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let program = idle_program().expect("the idle program builds");
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(program));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut blocks,
        &inputs,
        decoration.survive_rules(),
        decoration.world_states(),
        &mut cubes,
        &mut biome,
    );
    let dirt = VoxelId::from(corpus().default_state("minecraft:dirt").unwrap().number());
    let mut denied = DeniedAccesses::default();
    let mut rng = WorldgenRandom::new(0);
    let mut site = Site {
        volume: &mut region,
        states: world_states(),
        denied: &mut denied,
        rng: &mut rng,
    };
    for (name, write, [x, y, z], recorded) in cases {
        let at = BlockPos::new(x, y, z);
        match write {
            Write::Block => site.set(at, dirt),
            Write::Tick => site.schedule(PendingTick::Fluid {
                pos: at,
                fluid: Fluid::Water,
                delay: 0,
                priority: TickUrgency::Normal,
            }),
        }
        assert_eq!(site.denied.count(), recorded, "{name} at {at}");
    }
    let void_air = world_states().void_air;
    assert_ne!(void_air, world_states().air);
    assert_eq!(
        site.get(BlockPos::new(0, 16, 0)),
        void_air,
        "FEA-BND-001 read above the top"
    );
    assert_eq!(
        site.get(BlockPos::new(20, -1, -3)),
        void_air,
        "FEA-BND-001 read below the bottom in the ring"
    );
    assert_eq!(
        site.get(BlockPos::new(0, 15, 0)),
        stone,
        "the top layer is in the extent"
    );

    let near = BlockPos::new(20, 4, -3);
    site.set(near, dirt);
    assert_eq!(site.get(near), dirt, "the placement goes on");
    assert_eq!(
        site.denied.first(),
        Some(DeniedAccess {
            at: BlockPos::new(32, 4, 0),
            kind: AccessKind::Write,
            why: Denied::Outside
        }),
        "FEA-BND-005 names the first write outside the area"
    );
    let deltas = region.finish();
    assert!(deltas.iter().all(|(_, delta)| delta.ticks.is_empty()));
    assert_eq!(
        deltas
            .iter()
            .map(|(col, delta)| ((col.x, col.z), delta.writes.len()))
            .collect::<Vec<_>>(),
        vec![((1, -1), 1)]
    );
}

#[test]
fn a_tick_goes_to_the_column_it_falls_in() {
    use mcrs_minecraft_block_key::fluid_keys::Fluid;
    use mcrs_minecraft_scheduled_tick::{PendingTick, ScheduleTicks, TickUrgency};

    let snapshots = empty_region().unwrap();
    let mut blocks = ColumnBlocks::new(&Y_SECTIONS);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut cubes = mcrs_minecraft_worldgen_staging::RingCubes::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let program = idle_program().expect("the idle program builds");
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(program));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut blocks,
        &inputs,
        decoration.survive_rules(),
        decoration.world_states(),
        &mut cubes,
        &mut biome,
    );
    let tick = |pos| PendingTick::Fluid {
        pos,
        fluid: Fluid::Water,
        delay: 0,
        priority: TickUrgency::Normal,
    };
    let east = BlockPos::new(20, 8, 3);
    assert_eq!(region.schedule_tick(tick(east)), Ok(()));
    assert_eq!(
        region.schedule_tick(tick(BlockPos::new(32, 8, 0))),
        Err(Denied::Outside)
    );

    let deltas = region.finish();
    assert_eq!(deltas.len(), 1);
    let (col, delta) = &deltas[0];
    assert_eq!(*col, ColumnPos::new(1, 0));
    assert_eq!(delta.ticks, [tick(east)]);
}
