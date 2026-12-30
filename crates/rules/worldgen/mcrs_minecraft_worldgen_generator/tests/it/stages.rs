use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_heightmap::{HeightmapPredicates, build_column_heightmaps};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site};
use mcrs_minecraft_worldgen_generator::generator::decoration_seed;
use mcrs_minecraft_worldgen_generator_fixtures::column_plans::plan_alone;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_staging::{
    ColumnDelta, ColumnRegion, FilledSnapshot, RegionSnapshots, cell_index, merge_column, rank,
};
use mcrs_minecraft_worldgen_terrain::BetaCaveBlockIds;
use mcrs_minecraft_worldgen_terrain::{
    ColumnGenerator, ColumnProgram, FillGroup, FillWorker, TerrainContext, dimension_layout,
    fill_pooled,
};
use mcrs_voxel::{BlockPos, ColumnPos, LocalPos};
use std::sync::Arc;

use mcrs_minecraft_heightmap::heightmap_predicates;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::beta_populate_program;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::{
    bare_fill_context, dimension_worldgen, with_program,
};
use mcrs_minecraft_worldgen_staging::StagingStore;

use crate::fault::Checked;
use crate::fault::OrFault;

fn idle_program() -> Checked<FeatureProgram> {
    let (_, registry) = build_beta_biome_source()?;
    Ok(beta_populate_program(&registry, 0))
}

fn predicates() -> Checked<HeightmapPredicates> {
    Ok(heightmap_predicates(
        blocks(),
        block_tags().or_fault("the corpus block tags")?,
    ))
}

fn flat_snapshot(col: ColumnPos, layout: ColumnLayout, fill: VoxelId) -> FilledSnapshot {
    mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::flat_snapshot(
        col,
        layout,
        |_| Some(fill),
        None,
    )
}

fn region_of(center: ColumnPos, layout: ColumnLayout, fill: VoxelId) -> RegionSnapshots {
    mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::region_of(center, |col| {
        flat_snapshot(col, layout, fill)
    })
}

#[test]
fn the_writer_keeps_the_centre_and_routes_the_ring() -> Checked {
    let layout = ColumnLayout::new(0, 2).expect("a column extent");
    let center = ColumnPos::new(-1, 2);
    let snapshots = region_of(center, layout, VoxelId(1));
    let mut column = ColumnBlocks::new(layout);
    column.unpack(&snapshots[4].sections);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut region_writes = mcrs_minecraft_worldgen_staging::RegionWrites::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(idle_program()?));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut column,
        &inputs,
        &decoration.support,
        &mut region_writes,
        &mut biome,
    );

    let (cx, cz) = (center.x * 16 + 3, center.z * 16 + 4);
    let mut denied = DeniedAccesses::default();
    let mut rng = WorldgenRandom::new(0);
    let mut site = Site {
        volume: &mut region,
        states: world_states(),
        denied: &mut denied,
        rng: &mut rng,
    };
    site.set(BlockPos::new(cx, 20, cz), VoxelId(7));
    site.set(BlockPos::new(cx - 16, 20, cz), VoxelId(8));
    site.set(BlockPos::new(cx, 20, cz + 16), VoxelId(9));
    site.set(BlockPos::new(cx, 300, cz), VoxelId(10));

    assert_eq!(
        site.get(BlockPos::new(cx, 20, cz)),
        VoxelId(7),
        "own centre write"
    );
    assert_eq!(
        site.get(BlockPos::new(cx - 16, 20, cz)),
        VoxelId(8),
        "own ring write"
    );
    assert_eq!(
        site.get(BlockPos::new(cx, 21, cz)),
        VoxelId(1),
        "the filled block"
    );
    assert_eq!(
        site.get(BlockPos::new(cx, 300, cz)),
        world_states().void_air,
        "above the column"
    );

    let deltas = region.finish();
    assert_eq!(deltas.len(), 3, "centre plus two ring columns");
    for (target, delta) in &deltas {
        assert_eq!(delta.source_rank, rank(center));
        assert_eq!(delta.writes.len(), 1, "{target:?} took one write");
    }
    assert!(deltas.iter().any(|(target, _)| *target == center));
    Ok(())
}

#[test]
fn an_entity_reaches_the_column_under_it_and_merges_in_once() -> Checked {
    use mcrs_minecraft_worldgen_template_place::witch;

    let layout = ColumnLayout::new(0, 2).expect("a column extent");
    let center = ColumnPos::new(-1, 2);
    let snapshots = region_of(center, layout, VoxelId(1));
    let mut column = ColumnBlocks::new(layout);
    column.unpack(&snapshots[4].sections);
    let ctx = bare_fill_context(build_beta_router().unwrap());
    let mut region_writes = mcrs_minecraft_worldgen_staging::RegionWrites::default();
    let mut biome = mcrs_minecraft_worldgen_seed_map::BiomeBuffers::default();
    let inputs = ctx.terrain.region_inputs();
    let decoration = with_program(&ctx, Arc::new(idle_program()?));
    let mut region = ColumnRegion::new(
        &snapshots,
        &mut column,
        &inputs,
        &decoration.support,
        &mut region_writes,
        &mut biome,
    );
    let mut rng = WorldgenRandom::new(3);
    let own = witch(
        BlockPos::new(center.x * 16 + 3, 20, center.z * 16 + 4),
        &mut rng,
    );
    let west = ColumnPos::new(center.x - 1, center.z);
    let neighbour = witch(BlockPos::new(west.x * 16 + 15, 20, west.z * 16), &mut rng);
    assert_eq!(
        neighbour.column(),
        west,
        "the block's bottom centre floors into its column"
    );
    region.spawn_entities(vec![own.clone(), neighbour.clone()]);

    let deltas = region.finish();
    assert_eq!(deltas.len(), 2);
    let of = |col: ColumnPos| &deltas.iter().find(|(target, _)| *target == col).unwrap().1;
    assert_eq!(of(center).entities, vec![own]);
    assert_eq!(of(west).entities, vec![neighbour.clone()]);
    assert!(of(west).writes.is_empty());

    let merged = merge_column(
        flat_snapshot(west, layout, VoxelId(1)),
        &[Arc::new(ColumnDelta {
            source_rank: rank(center),
            writes: Vec::new(),
            block_entities: Vec::new(),
            entities: of(west).entities.clone(),
            ticks: Vec::new(),
        })],
        &predicates()?,
        &[],
    );
    assert_eq!(merged.entities, vec![neighbour]);
    Ok(())
}

#[test]
fn a_merge_applies_deltas_in_ascending_rank() -> Checked {
    let layout = ColumnLayout::new(0, 1).expect("a column extent");
    let col = ColumnPos::new(0, 0);
    let snapshot = flat_snapshot(col, layout, VoxelId(1));
    let cell = cell_index(0, LocalPos::new(5, 6, 7));
    let mut store = StagingStore::default();
    for source in [
        ColumnPos::new(-1, 1),
        ColumnPos::new(0, -1),
        ColumnPos::new(1, -1),
    ] {
        let rank = rank(source);
        store.push_delta(
            source,
            0,
            col,
            ColumnDelta {
                source_rank: rank,
                writes: vec![(cell, VoxelId(u16::from(rank) * 10))],
                block_entities: Vec::new(),
                entities: Vec::new(),
                ticks: Vec::new(),
            },
        );
    }
    let merged = merge_column(snapshot.clone(), &store.deltas(col, 0), &predicates()?, &[]);
    let (palette, _) = merged.sections[0].as_ref().expect("the section survives");
    assert_eq!(
        palette.0.get(5, 6, 7),
        Some(VoxelId(70)),
        "the highest rank stands whatever order the deltas arrived in"
    );
    assert_eq!(
        palette.0.get(0, 0, 0),
        Some(VoxelId(1)),
        "the fill is untouched"
    );
    Ok(())
}

#[test]
fn a_merge_repairs_the_heightmaps_of_the_columns_it_wrote_and_keeps_the_rest() -> Checked {
    let layout = ColumnLayout::new(0, 2).expect("a column extent");
    let col = ColumnPos::new(0, 0);
    let mut snapshot = flat_snapshot(col, layout, VoxelId(1));
    snapshot.maps = build_column_heightmaps(&snapshot.sections, layout, &predicates()?);
    let air = VoxelId(0);
    let writes = vec![
        (cell_index(1, LocalPos::new(5, 15, 7)), air),
        (cell_index(1, LocalPos::new(5, 14, 7)), air),
        (cell_index(1, LocalPos::new(0, 3, 0)), air),
        (cell_index(0, LocalPos::new(9, 0, 2)), air),
    ];
    let delta = Arc::new(ColumnDelta {
        source_rank: rank(col),
        writes,
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    });
    let merged = merge_column(snapshot, std::slice::from_ref(&delta), &predicates()?, &[]);
    let rebuilt = build_column_heightmaps(&merged.sections, layout, &predicates()?);
    let kept = merged.maps;
    assert_eq!(kept.surface.0.get(5, 7), 30);
    for (kept, rebuilt) in [
        (&kept.surface.0, &rebuilt.surface.0),
        (&kept.solid.0, &rebuilt.solid.0),
        (&kept.motion.0, &rebuilt.motion.0),
        (&kept.no_leaves.0, &rebuilt.no_leaves.0),
    ] {
        assert_eq!(kept.raw_longs(), rebuilt.raw_longs());
    }
    Ok(())
}

fn saved(typed: TypedBlockEntity) -> Checked<SavedBlockEntity> {
    Ok(SavedBlockEntity::from_typed(typed)?)
}

#[test]
fn a_merge_carries_the_block_entities_the_snapshot_arrived_with() -> Checked {
    let layout = ColumnLayout::new(0, 1).expect("a column extent");
    let col = ColumnPos::new(1, -1);
    let mut snapshot = flat_snapshot(col, layout, VoxelId(1));
    let block_entity_of_state = [None, Some(BlockEntityType::Beehive)];
    snapshot.block_entities = vec![saved(TypedBlockEntity::Beehive {
        x: 20,
        y: 7,
        z: -10,
        bees: Vec::new(),
    })?];

    let merged = merge_column(
        snapshot.clone(),
        &[],
        &predicates()?,
        &block_entity_of_state,
    );
    assert_eq!(
        merged.block_entities, snapshot.block_entities,
        "a snapshot's block entities reach its delivery"
    );

    let delta = Arc::new(ColumnDelta {
        source_rank: rank(col),
        writes: Vec::new(),
        block_entities: vec![saved(TypedBlockEntity::chest(
            BlockPos::new(21, 8, -11),
            "minecraft:chests/simple_dungeon".to_owned(),
            0,
        ))?],
        entities: Vec::new(),
        ticks: Vec::new(),
    });
    let merged = merge_column(
        snapshot.clone(),
        std::slice::from_ref(&delta),
        &predicates()?,
        &block_entity_of_state,
    );
    assert_eq!(
        merged.block_entities.len(),
        2,
        "and the ones a neighbour's run grew join them"
    );
    Ok(())
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_terrain_maps_are_taken_after_the_carvers() {
        use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::beta_carver_table;

        let terrain = Arc::new(build_beta_router().unwrap());
        let (source, _) =
            mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source()
                .unwrap();
        let source = Arc::new(source);
        let decoration =
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::feature_decoration(
                &terrain, None,
            );
        let carved = dimension_worldgen(
            TerrainContext {
                layout: dimension_layout(&terrain.router, -64, 24).expect("a column extent"),
                blocks: blocks().0.clone(),
                predicates: heightmap_predicates(blocks(), block_tags().unwrap()),
                program: ColumnProgram {
                    generator: ColumnGenerator::Beta {
                        ids: BetaCaveBlockIds::resolve(&blocks().0),
                        lookup: match &*source {
                            mcrs_minecraft_biome::source::BiomeSource::Beta { lookup, .. } => {
                                Arc::clone(lookup)
                            }
                            _ => panic!("the Beta fixture has a Beta biome source"),
                        },
                    },
                    biomes:
                        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::column_biomes(
                            &source,
                        ),
                    carvers: Some(Arc::new(beta_carver_table(&source))),
                },
                terrain,
                material: None,
            },
            decoration,
        );
        let mut uncarved = carved.clone();
        uncarved.terrain.program.carvers = None;

        let mut scratch = FillWorker::default();
        let mut group = FillGroup::default();
        let mut column = ColumnBlocks::new(carved.terrain.layout);
        let mut opened = 0;
        let columns = (-5..=5).flat_map(|x| (-5..=5).map(move |z| ColumnPos::new(x, z)));
        for col in columns {
            let after = fill_pooled(
                &carved.terrain,
                &carved.structures,
                col,
                plan_alone(&carved, col),
                &mut group,
                &mut column,
                &mut scratch,
            )
            .unwrap();
            let before = fill_pooled(
                &uncarved.terrain,
                &uncarved.structures,
                col,
                plan_alone(&uncarved, col),
                &mut group,
                &mut column,
                &mut scratch,
            )
            .unwrap();
            let (terrain, maps) = (after.terrain, after.maps);
            let before = before.terrain;
            for index in 0..256 {
                let (lx, lz) = (index / 16, index % 16);
                assert_eq!(
                    terrain.surface.get(lx, lz),
                    maps.surface.0.get(lx, lz),
                    "WORLD_SURFACE_WG of {col:?} at ({lx}, {lz})"
                );
                assert_eq!(
                    terrain.solid.get(lx, lz),
                    maps.solid.0.get(lx, lz),
                    "OCEAN_FLOOR_WG of {col:?} at ({lx}, {lz})"
                );
                opened += usize::from(terrain.surface.get(lx, lz) < before.surface.get(lx, lz));
            }
        }
        assert!(
            opened > 0,
            "no cave opened the surface in the sampled columns"
        );
    }
}

#[test]
fn a_merge_drops_the_block_entity_of_an_overwritten_block() -> Checked {
    let layout = ColumnLayout::new(4, 1).expect("a column extent");
    let col = ColumnPos::new(0, 0);
    let (stone, chest, barrel) = (VoxelId(1), VoxelId(2), VoxelId(3));
    let snapshot = flat_snapshot(col, layout, stone);
    let at = BlockPos::new(3, 70, 5);
    let cell = cell_index(0, LocalPos::from(at));
    let entity = |seed| {
        saved(TypedBlockEntity::chest(
            at,
            "minecraft:chests/simple_dungeon".to_owned(),
            seed,
        ))
    };
    let placed = Arc::new(ColumnDelta {
        source_rank: 2,
        writes: vec![(cell, chest)],
        block_entities: vec![entity(1)?],
        entities: Vec::new(),
        ticks: Vec::new(),
    });
    let mut block_entity_of_state = vec![None; usize::from(chest.0)];
    block_entity_of_state.push(Some(BlockEntityType::Chest));
    block_entity_of_state.push(Some(BlockEntityType::Barrel));

    let merged = merge_column(
        snapshot.clone(),
        std::slice::from_ref(&placed),
        &predicates()?,
        &block_entity_of_state,
    );
    assert_eq!(merged.block_entities, vec![entity(1)?], "the chest stands");

    let replaced = Arc::new(ColumnDelta {
        source_rank: 5,
        writes: vec![(cell, chest)],
        block_entities: vec![entity(2)?],
        entities: Vec::new(),
        ticks: Vec::new(),
    });
    let merged = merge_column(
        snapshot.clone(),
        &[Arc::clone(&placed), replaced],
        &predicates()?,
        &block_entity_of_state,
    );
    assert_eq!(
        merged.block_entities,
        vec![entity(2)?],
        "the last entity written at a position stands alone"
    );

    let barrelled = Arc::new(ColumnDelta {
        source_rank: 5,
        writes: vec![(cell, barrel)],
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    });
    let merged = merge_column(
        snapshot.clone(),
        &[Arc::clone(&placed), barrelled],
        &predicates()?,
        &block_entity_of_state,
    );
    assert!(
        merged.block_entities.is_empty(),
        "a block with another block entity type does not take the one written before it"
    );

    let buried = Arc::new(ColumnDelta {
        source_rank: 5,
        writes: vec![(cell, stone)],
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    });
    let merged = merge_column(
        snapshot.clone(),
        &[placed, buried],
        &predicates()?,
        &block_entity_of_state,
    );
    assert!(
        merged.block_entities.is_empty(),
        "a block without an entity buries the one written before it"
    );
    Ok(())
}

#[test]
fn the_decoration_seed_is_the_reference_chain() {
    for (chunk_x, chunk_z, stream_seed) in [
        (0, 0, 64320i64),
        (7, -3, 707511858771705856),
        (-12, 25, 6263296114296960368),
    ] {
        let seed = decoration_seed(0x5EED, chunk_x * 16, chunk_z * 16);
        assert_eq!(seed.wrapping_add(19 + 40_000), stream_seed);
    }
}
