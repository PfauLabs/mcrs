use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_block::definition::BlockStateFlags;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_chunk::{ColumnHeights, VoxelId};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_columns::{
    BlockHeightmapPredicates, PendingColumnHeightmaps, prime_column_heightmaps,
    update_column_heightmaps,
};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_section::section_states;
use mcrs_minecraft_heightmap::*;
use mcrs_minecraft_volume::{ColumnLayout, SectionBlocksMut};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};
use std::sync::OnceLock;

fn corpus() -> &'static Blocks {
    &mcrs_minecraft_registry_fixtures::test_corpus().0
}

fn block_tags() -> Option<&'static mcrs_minecraft_registries::Tags<Block>> {
    static TAGS: OnceLock<Option<mcrs_minecraft_registries::Tags<Block>>> = OnceLock::new();
    TAGS.get_or_init(|| mcrs_minecraft_registry_fixtures::test_registries().tags::<Block>())
        .as_ref()
}

fn predicates() -> Option<&'static HeightmapPredicates> {
    static TABLE: OnceLock<Option<HeightmapPredicates>> = OnceLock::new();
    TABLE
        .get_or_init(|| Some(heightmap_predicates(corpus(), block_tags()?)))
        .as_ref()
}

fn state_of(block: &str) -> Option<VoxelId> {
    corpus()
        .block(block)
        .map(|block| block.default_state_id.number().into())
}

#[test]
fn air_never_blocks_motion() {
    let blocks = corpus();
    let table = predicates().unwrap();
    for state in blocks.states() {
        let id = VoxelId(state.number());
        if blocks.state(state).flags.contains(BlockStateFlags::IS_AIR) {
            assert_eq!(
                table.get(id),
                HeightmapKinds::empty(),
                "air state {} satisfies a heightmap predicate",
                state.number()
            );
        }
    }
}

#[test]
fn water_and_leaves_land_where_the_lattice_says() {
    let table = predicates().unwrap();
    let water = table.get(state_of("minecraft:water").unwrap());
    assert_eq!(
        water,
        HeightmapKinds::SURFACE | HeightmapKinds::MOTION | HeightmapKinds::NO_LEAVES
    );

    let leaves = table.get(state_of("minecraft:oak_leaves").unwrap());
    assert_eq!(
        leaves,
        HeightmapKinds::SURFACE | HeightmapKinds::SOLID | HeightmapKinds::MOTION
    );

    assert_eq!(
        table.get(state_of("minecraft:stone").unwrap()),
        HeightmapKinds::all()
    );
    assert_eq!(
        table.get(state_of("minecraft:glass").unwrap()),
        HeightmapKinds::all()
    );
    assert_eq!(
        table.get(state_of("minecraft:air").unwrap()),
        HeightmapKinds::empty()
    );
    assert_eq!(
        table.get(state_of("minecraft:short_grass").unwrap()),
        HeightmapKinds::SURFACE
    );
}

fn naive_heightmaps(
    sections: &[Option<(BlockPalette, BiomePalette)>],
    layout: ColumnLayout,
    table: &HeightmapPredicates,
) -> Option<ColumnHeightmapSet> {
    let first = layout.min_section_y();
    let last = layout.max_section_y();
    let min_y = layout.min_y();
    let mut set = ColumnHeightmapSet::new(layout);
    for kind in [
        HeightmapKinds::SURFACE,
        HeightmapKinds::SOLID,
        HeightmapKinds::MOTION,
        HeightmapKinds::NO_LEAVES,
    ] {
        for z in 0..16usize {
            for x in 0..16usize {
                let mut found = min_y;
                for y in (min_y..(last + 1) * 16).rev() {
                    let index = (y.div_euclid(16) - first) as usize;
                    let Some((blocks, _)) = sections.get(index)?.as_ref() else {
                        continue;
                    };
                    let id = blocks.0.get(x, y.rem_euclid(16) as usize, z)?;
                    if table.get(id).contains(kind) {
                        found = y + 1;
                        break;
                    }
                }
                set.set(kind, x, z, found);
            }
        }
    }
    Some(set)
}

fn assert_same(built: &ColumnHeightmapSet, expected: &ColumnHeightmapSet, what: &str) {
    for (name, a, b) in [
        ("surface", &built.surface.0, &expected.surface.0),
        ("solid", &built.solid.0, &expected.solid.0),
        ("motion", &built.motion.0, &expected.motion.0),
        ("no_leaves", &built.no_leaves.0, &expected.no_leaves.0),
    ] {
        for z in 0..16usize {
            for x in 0..16usize {
                assert_eq!(a.get(x, z), b.get(x, z), "{what}: {name} at ({x}, {z})");
            }
        }
    }
}

fn sample_column() -> Option<(Vec<Option<(BlockPalette, BiomePalette)>>, ColumnLayout)> {
    let layout = ColumnLayout::new(0, 4)?;
    let mut sections: Vec<Option<(BlockPalette, BiomePalette)>> =
        vec![Some((BlockPalette::default(), BiomePalette::default())); 4];

    let stone = state_of("minecraft:stone")?;
    let sand = state_of("minecraft:sand")?;
    let water = state_of("minecraft:water")?;
    let log = state_of("minecraft:oak_log")?;
    let leaves = state_of("minecraft:oak_leaves")?;
    let glass = state_of("minecraft:glass")?;
    let grass = state_of("minecraft:short_grass")?;

    let put = |sections: &mut Vec<Option<(BlockPalette, BiomePalette)>>,
               x: usize,
               y: i32,
               z: usize,
               id: VoxelId|
     -> Option<()> {
        let (blocks, _) = sections.get_mut((y / 16) as usize)?.as_mut()?;
        blocks.set_cell(x, (y % 16) as usize, z, id);
        Some(())
    };

    for z in 0..16usize {
        for x in 0..16usize {
            for y in 0..20 {
                put(&mut sections, x, y, z, stone)?;
            }
        }
    }

    for z in 0..16usize {
        put(&mut sections, 0, 20, z, sand)?;
        for y in 21..40 {
            put(&mut sections, 0, y, z, water)?;
        }
    }
    for z in 0..16usize {
        for y in 20..28 {
            put(&mut sections, 1, y, z, log)?;
        }
        for y in 28..33 {
            put(&mut sections, 1, y, z, leaves)?;
        }
    }
    for z in 0..16usize {
        put(&mut sections, 2, 20, z, glass)?;
    }
    for z in 0..16usize {
        put(&mut sections, 3, 20, z, grass)?;
    }
    for z in 0..16usize {
        for y in 0..20 {
            put(&mut sections, 4, y, z, stone)?;
        }
        put(&mut sections, 4, 63, z, stone)?;
    }
    for z in 0..16usize {
        for y in 0..20 {
            put(&mut sections, 5, y, z, VoxelId::default())?;
        }
    }

    Some((sections, layout))
}

#[test]
fn the_fused_pass_matches_the_naive_scan() {
    let table = predicates().unwrap();
    let (sections, layout) = sample_column().unwrap();
    let built = build_column_heightmaps(&sections, layout, table);
    let expected = naive_heightmaps(&sections, layout, table).unwrap();
    assert_same(&built, &expected, "sample column");

    assert_eq!(built.surface.0.get(0, 0), 40);
    assert_eq!(built.solid.0.get(0, 0), 21);
    assert_eq!(built.no_leaves.0.get(0, 0), 40);
    assert_eq!(built.motion.0.get(0, 0), 40);

    assert_eq!(built.surface.0.get(1, 0), 33);
    assert_eq!(built.solid.0.get(1, 0), 33);
    assert_eq!(built.no_leaves.0.get(1, 0), 28);
    assert_eq!(built.motion.0.get(1, 0), 33);

    assert_eq!(built.surface.0.get(3, 0), 21);
    assert_eq!(built.solid.0.get(3, 0), 20);
    assert_eq!(built.no_leaves.0.get(3, 0), 20);

    assert_eq!(built.surface.0.get(5, 0), 0);
    assert_eq!(built.solid.0.get(5, 0), 0);
}

#[test]
fn an_empty_column_reports_its_floor() {
    let table = predicates().unwrap();
    let layout = ColumnLayout::new(-4, 2).expect("a column extent");
    let sections: Vec<Option<(BlockPalette, BiomePalette)>> =
        vec![Some((BlockPalette::default(), BiomePalette::default())); 2];
    let built = build_column_heightmaps(&sections, layout, table);
    assert_eq!(built.surface.0.get(7, 9), -64);
    assert_eq!(built.motion.0.get(7, 9), -64);
}

#[test]
fn a_dense_section_of_the_wrong_length_is_an_error() {
    let table = predicates().unwrap();
    let layout = ColumnLayout::new(-4, 2).expect("a column extent");
    let whole = vec![VoxelId(0); LocalPos::COUNT];
    let short = vec![VoxelId(0); LocalPos::COUNT - 1];
    let built = build_dense_heightmaps(
        layout,
        HeightmapKinds::all(),
        |index| if index == 0 { &whole } else { &short },
        table,
    );
    assert_eq!(
        built.err(),
        Some(SectionLengthError {
            section: 1,
            cells: LocalPos::COUNT - 1,
        })
    );
}

fn spawn_column(
    sections: &[Option<(BlockPalette, BiomePalette)>],
    layout: ColumnLayout,
) -> Option<(App, Entity, Vec<Entity>)> {
    use mcrs_minecraft_engine_section::{
        ColumnIndex, ColumnSections, ColumnSlot, SectionIndex, Ticking,
    };

    let mut app = App::new();
    app.add_message::<BlockPlaced>();
    app.insert_resource(BlockHeightmapPredicates(predicates()?.clone()));
    app.add_systems(
        bevy_app::Update,
        update_column_heightmaps.run_if(resource_exists::<BlockHeightmapPredicates>),
    );

    let first = layout.min_section_y();
    let height = layout.height().get();
    let min_y = layout.min_y();
    let slot = |entity| ColumnSlot { entity };

    let other_column = app.world_mut().spawn(ColumnHeightmapSet::new(layout)).id();
    let mut other_index = ColumnIndex::default();
    other_index.insert(ColumnPos::new(0, 0), slot(other_column));
    app.world_mut().spawn((
        other_index,
        SectionIndex::new(),
        DimensionTypeConfig::new(min_y, height),
    ));

    let dim = app
        .world_mut()
        .spawn(DimensionTypeConfig::new(min_y, height))
        .id();
    let mut section_index = SectionIndex::new();
    let section_entities: Vec<Entity> = sections
        .iter()
        .zip(layout.section_ys())
        .map(|(section, section_y)| {
            let blocks = section.as_ref().map(|(b, _)| b.clone()).unwrap_or_default();
            let states = section_states(&blocks, corpus().state_count());
            let entity = app.world_mut().spawn(InDimension(dim)).id();
            let pos = SectionPos::new(0, section_y, 0);
            section_index.insert(pos, entity);
            section_index.land(pos, entity, ChunkBlocks::new(states), None, Ticking::Static);
            entity
        })
        .collect();

    let mut chunks = ColumnSections::new(first, layout.sections().get() as usize);
    for (section_y, &entity) in layout.section_ys().zip(&section_entities) {
        chunks.set_loaded(section_y, entity);
    }
    let column = app
        .world_mut()
        .spawn((chunks, ColumnHeightmapSet::new(layout)))
        .id();
    let mut index = ColumnIndex::default();
    index.insert(ColumnPos::new(0, 0), slot(column));
    app.world_mut()
        .entity_mut(dim)
        .insert((index, section_index));

    Some((app, column, section_entities))
}

fn write_maps(app: &mut App, column: Entity, built: &ColumnHeightmapSet) {
    app.world_mut().entity_mut(column).insert(built.clone());
}

fn read_maps(app: &App, column: Entity) -> Option<ColumnHeightmapSet> {
    let entity = app.world().entity(column);
    Some(ColumnHeightmapSet {
        surface: entity.get::<SurfaceHeightmap>().cloned()?,
        solid: entity.get::<SolidHeightmap>().cloned()?,
        motion: entity.get::<MotionHeightmap>().cloned()?,
        no_leaves: entity.get::<NoLeavesHeightmap>().cloned()?,
    })
}

#[test]
fn a_series_of_edits_stays_bit_for_bit_equal_to_a_rebuild() {
    use mcrs_minecraft_engine_section::SectionIndex;
    use mcrs_minecraft_random_tick::BlockUpdateFlags;

    let table = predicates().unwrap();
    let (mut sections, layout) = sample_column().unwrap();
    let (mut app, column, section_entities) = spawn_column(&sections, layout).unwrap();
    write_maps(
        &mut app,
        column,
        &build_column_heightmaps(&sections, layout, table),
    );

    let air = VoxelId::default();
    let edits = [
        (0usize, 39i32, 0usize, air),
        (0, 38, 0, air),
        (1, 32, 0, air),
        (1, 31, 0, air),
        (2, 20, 0, air),
        (5, 41, 0, state_of("minecraft:stone").unwrap()),
        (3, 21, 0, state_of("minecraft:short_grass").unwrap()),
        (4, 5, 0, air),
        (0, 20, 0, state_of("minecraft:water").unwrap()),
        (4, 63, 0, state_of("minecraft:oak_leaves").unwrap()),
        (4, 63, 0, air),
    ];

    for (x, y, z, id) in edits {
        let index = (y / 16) as usize;
        let (blocks, _) = sections[index].as_mut().unwrap();
        let old = blocks.set_cell(x, (y % 16) as usize, z, id).unwrap();
        let state = |id: VoxelId| BlockStateId::checked(id.0, corpus().state_count()).unwrap();
        let block_pos = BlockPos::new(x as i32, y, z as i32);
        let InDimension(dim) = *app
            .world()
            .get::<InDimension>(section_entities[index])
            .unwrap();
        app.world_mut()
            .get_mut::<SectionIndex>(dim)
            .unwrap()
            .section_mut(SectionPos::new(0, y / 16, 0), None)
            .unwrap()
            .set(LocalPos::from(block_pos), state(id));
        app.world_mut().write_message(BlockPlaced {
            chunk: section_entities[index],
            chunk_pos: SectionPos::new(0, y / 16, 0),
            block_pos,
            old_state: state(old),
            new_state: state(id),
            flags: BlockUpdateFlags::all(),
        });
        app.update();

        let rebuilt = build_column_heightmaps(&sections, layout, table);
        assert_same(
            &read_maps(&app, column).unwrap(),
            &rebuilt,
            &format!("after ({x}, {y}, {z})"),
        );
    }
}

#[test]
fn priming_merges_partial_ranges_with_max() {
    use mcrs_minecraft_engine_section::{ColumnIndex, ColumnSlot};

    let mut app = App::new();
    app.init_resource::<PendingColumnHeightmaps>();
    app.add_systems(
        bevy_app::Update,
        prime_column_heightmaps
            .run_if(|pending: Res<PendingColumnHeightmaps>| !pending.0.is_empty()),
    );

    let slot = |entity| ColumnSlot { entity };
    let other_column = app.world_mut().spawn_empty().id();
    let mut other_index = ColumnIndex::default();
    other_index.insert(ColumnPos::new(2, -3), slot(other_column));
    let other_dim = app
        .world_mut()
        .spawn((other_index, DimensionTypeConfig::new(0, 256)))
        .id();
    app.world_mut()
        .entity_mut(other_column)
        .insert(InDimension(other_dim));

    let dim = app
        .world_mut()
        .spawn((ColumnIndex::default(), DimensionTypeConfig::new(-64, 384)))
        .id();
    let column = app.world_mut().spawn(InDimension(dim)).id();
    app.world_mut()
        .get_mut::<ColumnIndex>(dim)
        .unwrap()
        .insert(ColumnPos::new(2, -3), slot(column));

    let mut upper = ColumnHeightmapSet::new(ColumnLayout::new(4, 4).expect("a column extent"));
    upper.surface.0.set(1, 1, 90);
    upper.solid.0.set(1, 1, 64);
    let mut lower = ColumnHeightmapSet::new(ColumnLayout::new(0, 4).expect("a column extent"));
    lower.surface.0.set(1, 1, 30);
    lower.solid.0.set(1, 1, 12);

    for built in [lower, upper] {
        app.world_mut()
            .resource_mut::<PendingColumnHeightmaps>()
            .0
            .insert((dim, ColumnPos::new(2, -3)), built);
        app.update();
    }

    assert!(app.world().get::<SurfaceHeightmap>(other_column).is_none());
    let entity = app.world().entity(column);
    let surface = entity
        .get::<SurfaceHeightmap>()
        .expect("priming attached it");
    let solid = entity.get::<SolidHeightmap>().expect("priming attached it");
    assert_eq!(surface.0.height(), 384);
    assert_eq!(surface.0.min_y(), -64);
    assert_eq!(surface.0.get(1, 1), 90);
    assert_eq!(solid.0.get(1, 1), 12);
    assert_eq!(surface.0.get(0, 0), -64);
    assert!(
        app.world()
            .resource::<PendingColumnHeightmaps>()
            .0
            .is_empty()
    );
}

#[test]
fn heightmap_set_get_round_trip() {
    let mut h = ColumnHeights::new(core::num::NonZeroU32::new(384).unwrap(), -64);
    for z in 0..SectionPos::SIZE {
        for x in 0..SectionPos::SIZE {
            let y = (z * SectionPos::SIZE + x) as i32 - 64;
            h.set(x, z, y);
        }
    }
    for z in 0..SectionPos::SIZE {
        for x in 0..SectionPos::SIZE {
            let y = (z * SectionPos::SIZE + x) as i32 - 64;
            assert_eq!(h.get(x, z), y, "scalar mismatch at ({x}, {z})");
        }
    }
}

#[test]
fn heightmap_packs_entries_lowest_index_in_lowest_bits() {
    let mut h = ColumnHeights::new(core::num::NonZeroU32::new(384).unwrap(), 0);
    h.set(0, 0, 5);
    h.set(1, 0, 10);
    h.set(2, 0, 15);
    let expected = 5u64 | (10u64 << 9) | (15u64 << 18);
    assert_eq!(
        h.raw_longs()[0],
        expected,
        "entry n must occupy bits [n*bits, (n+1)*bits) of the long array"
    );
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_tag_predicates_are_the_same_for_every_state_of_a_block() {
        let blocks = corpus();
        let table = predicates().unwrap();
        for block in blocks.blocks() {
            let solid = table.get(VoxelId(block.base_state_id.number())) & HeightmapKinds::SOLID;
            let dry = |state: BlockStateId| blocks.state(state).fluid.is_none();
            let no_leaves = (0..block.state_count)
                .filter_map(|offset| block.state_at(offset))
                .find(|&state| dry(state))
                .map(|state| table.get(VoxelId(state.number())) & HeightmapKinds::NO_LEAVES);
            for offset in 0..block.state_count {
                let Some(state) = block.state_at(offset) else {
                    continue;
                };
                let id = VoxelId(state.number());
                let name = block.identifier.as_str();
                assert_eq!(
                    table.get(id) & HeightmapKinds::SOLID,
                    solid,
                    "{name} state {offset} disagrees with its block"
                );
                if dry(state) {
                    assert_eq!(
                        Some(table.get(id) & HeightmapKinds::NO_LEAVES),
                        no_leaves,
                        "{name} state {offset} disagrees with its block"
                    );
                }
            }
        }
    }
}
