use std::num::NonZeroU32;

use bevy_app::{App, Last};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Entity, ResMut, Resource, With, World};
use bevy_math::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_chunk::{BlockLight, ChunkBlocks, ColumnHeights, SectionStates, SkyLight};
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobAnswer, JobPoint};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::{ColumnChange, PacketPayload};
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_engine_column_lifecycle::ColumnTicket;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_section::{
    ColumnIndex, SectionIndex, SectionStage, SectionStageChanged, Ticking,
};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_heightmap::{
    MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLightUpdate;
use mcrs_minecraft_protocol_clientbound::light_codec::{RowLight, unpack_light_data};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_vanilla_light::{LightBudget, LightLink};
use mcrs_minecraft_volume::SectionBlocksMut;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

use crate::host_app;

const SECTIONS: std::ops::Range<i32> = -4..20;
const STONE_SECTION_Y: i32 = 0;

fn state(blocks: &Blocks, name: &str) -> BlockStateId {
    blocks
        .block(name)
        .unwrap_or_else(|| panic!("{name} is declared"))
        .default_state_id
}

fn filled(block: BlockStateId) -> SectionStates {
    SectionStates::Homogeneous(block)
}

fn at_start_of_tick<R: Send + 'static>(
    app: &mut App,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> R {
    let answer = order_at_tick_start(app, job);
    app.update();
    answer.take().expect("the dimension ran its tick")
}

fn order_at_tick_start<R: Send + 'static>(
    app: &App,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> JobAnswer<R> {
    let dimension = app
        .world()
        .try_query_filtered::<Entity, With<DimSubAppHandle>>()
        .and_then(|mut dimensions| dimensions.single(app.world()).ok())
        .expect("one dimension is spawned");
    host_app::send_job(app, dimension, JobPoint::TickStart, job)
}

fn light_one_column(app: &mut App, stone_floor: bool) {
    let blocks = app.world().resource::<Blocks>().clone();
    let air = state(&blocks, "minecraft:air");
    let stone = state(&blocks, "minecraft:stone");

    order_at_tick_start(app, move |world| {
        spawn_column(world, stone_floor, air, stone);
    });
    settle(app);
}

fn spawn_column(world: &mut World, stone_floor: bool, air: BlockStateId, stone: BlockStateId) {
    let dimension = world
        .query_filtered::<Entity, With<ColumnIndex>>()
        .iter(world)
        .next()
        .expect("the dimension entity");
    let config = *world
        .query::<&DimensionTypeConfig>()
        .single(world)
        .expect("the dimension's shape");
    let min_section = config.min_y >> 4;
    let rows = min_section..min_section + config.section_count as i32;
    let sections = ColumnPos::new(0, 0).square(1).flat_map(|column| {
        rows.clone()
            .map(move |y| SectionPos::new(column.x, y, column.z))
    });
    for pos in sections {
        let solid = stone_floor && pos.y == STONE_SECTION_Y;
        spawn_filled_section(world, dimension, pos, if solid { stone } else { air });
    }
}

fn spawn_filled_section(
    world: &mut World,
    dimension: Entity,
    pos: SectionPos,
    block: BlockStateId,
) {
    let section = spawn_loaded_section(world, dimension, pos, ChunkBlocks::new(filled(block)));
    world.write_message(SectionStageChanged::spawned(
        section,
        pos,
        dimension,
        SectionStage::Loaded,
    ));
}

fn spawn_loaded_section(
    world: &mut World,
    dimension: Entity,
    pos: SectionPos,
    blocks: ChunkBlocks,
) -> Entity {
    let section = world
        .spawn((
            pos,
            InDimension(dimension),
            SectionStage::Loaded,
            BiomePalette::Homogeneous(0),
        ))
        .id();
    let mut index = world
        .get_mut::<SectionIndex>(dimension)
        .expect("the dimension indexes its sections");
    index.insert(pos, section);
    index.land(pos, section, blocks, None, Ticking::Static);
    section
}

fn settle(app: &mut App) {
    app.update();
    for _ in 0..400 {
        if at_start_of_tick(app, |world| world.resource::<LightLink>().is_idle()) {
            return;
        }
    }
    panic!("light never settled");
}

fn published(app: &mut App, pos: SectionPos) -> (BlockLight, SkyLight) {
    at_start_of_tick(app, move |world| {
        let mut sections = world.query::<(&SectionPos, &BlockLight, &SkyLight)>();
        let (_, block, sky) = sections
            .iter(world)
            .find(|(at, _, _)| **at == pos)
            .unwrap_or_else(|| panic!("{pos:?} was published"));
        (block.clone(), sky.clone())
    })
}

fn spawn_dimension(id: &str) -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(WorldPlacement::Inline);
    open_dimension(&mut app, id);
    app
}

fn open_dimension(app: &mut App, id: &str) {
    host_app::enable_lighting(app);
    let key = id.parse().expect("a valid dimension id");
    DimensionJobs::add_to(app, key);
    host_app::enqueue_spawn(app, id, id);
    host_app::spawn_enqueued(app);
    let label = host_app::label_of(app, id);
    host_app::leave_missing_columns_unanswered(app, label);
}

fn place_torch(app: &mut App, at: BlockPos) -> u8 {
    let blocks = app.world().resource::<Blocks>().clone();
    let torch = state(&blocks, "minecraft:torch");
    let air = state(&blocks, "minecraft:air");
    let emission = blocks.state(torch).light_emission;
    order_at_tick_start(app, move |world| write_torch(world, at, air, torch));
    settle(app);
    emission
}

fn write_torch(world: &mut World, at: BlockPos, air: BlockStateId, torch: BlockStateId) {
    let chunk_pos = SectionPos::from(at);
    let mut sections = world.query::<(Entity, &SectionPos, &InDimension)>();
    let (chunk, dimension) = sections
        .iter(world)
        .find(|(_, pos, _)| **pos == chunk_pos)
        .map(|(entity, _, &InDimension(dimension))| (entity, dimension))
        .expect("the section holding the torch");
    world
        .get_mut::<SectionIndex>(dimension)
        .expect("the dimension indexes its sections")
        .into_inner()
        .section_mut(chunk_pos, None)
        .expect("the section has blocks")
        .set(LocalPos::from(at), torch);
    world.write_message(BlockPlaced {
        chunk,
        chunk_pos,
        block_pos: at,
        old_state: air,
        new_state: torch,
        flags: BlockUpdateFlags::empty(),
    });
}

fn a_placed_torch_lights_its_neighbourhood() {
    let mut app = spawn_dimension("minecraft:overworld");
    light_one_column(&mut app, true);

    let at = BlockPos::new(8, -8, 8);
    let emission = place_torch(&mut app, at);
    assert!(emission > 1, "a torch emits light");

    let chunk_pos = SectionPos::from(at);
    let (block, _) = published(&mut app, chunk_pos);
    assert_eq!(block.0.get(8, 8, 8), emission);
    assert_eq!(block.0.get(9, 8, 8), emission - 1);
    assert_eq!(block.0.get(8, 8, 10), emission - 2);
}

fn a_dimension_without_a_sky_publishes_none() {
    let mut app = spawn_dimension("minecraft:the_nether");
    light_one_column(&mut app, false);

    for y in [15, 0] {
        let (_, sky) = published(&mut app, SectionPos::new(0, y, 0));
        for local_y in [0, 8, 15] {
            assert_eq!(
                sky.0.get(8, local_y, 8),
                0,
                "section {y} has no sky to let in"
            );
        }
    }
}

#[derive(Resource, Default)]
struct CapturedLightUpdates(Vec<ColumnChange>);

fn capture_light_updates(
    mut reader: MessageReader<ColumnChange>,
    mut captured: ResMut<CapturedLightUpdates>,
) {
    for change in reader.read() {
        if matches!(change.payload, PacketPayload::LightUpdate(_)) {
            captured.0.push(change.clone());
        }
    }
}

const WIRE_ROWS: usize = 26;
fn torch_at() -> BlockPos {
    BlockPos::new(8, -8, 8)
}

fn wire_row(section_y: i32) -> usize {
    (section_y - SECTIONS.start + 1) as usize
}

fn nibble(
    chunk: &mcrs_minecraft_protocol_clientbound::chunk::LightChunk,
    x: usize,
    y: usize,
    z: usize,
) -> u8 {
    let idx = (y << 8) | (z << 4) | x;
    (chunk.0[idx >> 1] >> ((idx & 1) * 4)) & 0x0F
}

fn put_heightmaps(world: &mut World, column: ColumnPos) {
    let (index, config) = world
        .query::<(&ColumnIndex, &DimensionTypeConfig)>()
        .single(world)
        .expect("the dimension indexes its columns");
    let heights = ColumnHeights::new(
        NonZeroU32::new(config.height).expect("the dimension has a height"),
        config.min_y,
    );
    let entity = index.get(&column).expect("the column is loaded").entity;
    world.entity_mut(entity).insert((
        SurfaceHeightmap(heights.clone()),
        SolidHeightmap(heights.clone()),
        MotionHeightmap(heights.clone()),
        NoLeavesHeightmap(heights),
    ));
}

fn torch_delta(subscribed: bool) -> Vec<ColumnChange> {
    let mut app = host_app::make_host_app();
    app.insert_resource(WorldPlacement::Inline);
    app.add_dimension_plugin(|app: &mut App| {
        app.init_resource::<CapturedLightUpdates>();
        app.add_systems(Last, capture_light_updates);
    });
    open_dimension(&mut app, "minecraft:overworld");

    light_one_column(&mut app, true);

    let column = ColumnPos::new(0, 0);
    order_at_tick_start(&app, move |world| {
        put_heightmaps(world, column);
        world.write_message(ColumnTicket::Raise(column));
        if subscribed {
            host_app::want_column(world, column);
        }
    });
    for _ in 0..8 {
        app.update();
    }
    settle(&mut app);
    let captured =
        |world: &mut World| std::mem::take(&mut world.resource_mut::<CapturedLightUpdates>().0);
    order_at_tick_start(&app, captured);

    place_torch(&mut app, torch_at());

    at_start_of_tick(&mut app, captured)
}

fn a_torch_sends_one_delta_carrying_only_the_rows_it_changed() {
    let captured = torch_delta(true);

    assert_eq!(captured.len(), 1, "one change for one column");
    let packet = &captured[0];
    assert_eq!(packet.column, ColumnPos::new(0, 0));
    let PacketPayload::LightUpdate(update) = &packet.payload else {
        unreachable!("filtered above");
    };
    let ClientboundLightUpdate { x, z, light_data } = &**update;
    assert_eq!((x.0, z.0), (0, 0));

    let rows = unpack_light_data(light_data.clone(), WIRE_ROWS).expect("the delta decodes");
    let block = |row: usize| rows.rows().nth(row).map(|[_, block]| block);
    let torch_row = wire_row(SectionPos::from(torch_at()).y);
    match block(torch_row) {
        Some(RowLight::Filled(chunk)) => {
            assert_eq!(nibble(chunk, 8, 8, 8), 14, "the torch cell");
            assert_eq!(nibble(chunk, 9, 8, 8), 13, "one step away");
            assert_eq!(nibble(chunk, 8, 8, 10), 12, "two steps away");
        }
        other => panic!("the torch's own section is not filled: {other:?}"),
    }
    assert_eq!(
        block(wire_row(10)),
        Some(RowLight::Unchanged),
        "a section the torch cannot reach"
    );
    assert_eq!(
        block(0),
        Some(RowLight::Unchanged),
        "a delta never synthesizes the padding rows"
    );
    assert_eq!(block(WIRE_ROWS - 1), Some(RowLight::Unchanged));
    assert!(
        rows.rows().all(|[sky, _]| sky == RowLight::Unchanged),
        "a torch changes no sky light"
    );
}

fn a_column_no_client_holds_gets_no_delta() {
    let captured = torch_delta(false);
    assert!(
        captured.is_empty(),
        "a delta for an unsent column is meaningless: {captured:?}"
    );
}

const SPREAD: [(i32, i32); 6] = [(0, 0), (2, 0), (0, 2), (4, 0), (0, 4), (4, 4)];

fn spawn_spread(world: &mut World, air: BlockStateId, stone: BlockStateId) {
    let dimension = world
        .query_filtered::<Entity, With<ColumnIndex>>()
        .iter(world)
        .next()
        .expect("the dimension entity");
    for (x, z) in SPREAD {
        for y in SECTIONS {
            let solid = y == STONE_SECTION_Y;
            let pos = SectionPos::new(x, y, z);
            spawn_filled_section(world, dimension, pos, if solid { stone } else { air });
        }
    }
}

fn the_column_under_the_player_is_lit_before_the_far_ones() {
    let mut app = host_app::make_host_app();
    open_dimension(&mut app, "minecraft:overworld");
    let blocks = app.world().resource::<Blocks>().clone();
    let stone = state(&blocks, "minecraft:stone");
    let air = state(&blocks, "minecraft:air");

    at_start_of_tick(&mut app, |world| {
        world.insert_resource(LightBudget {
            cells_per_epoch: 1,
            epochs_in_flight: 1,
        });
        world.spawn((
            Player,
            Owner(PlayerSession(1)),
            Transform::from_translation(DVec3::new(8.0, 64.0, 8.0)),
        ));
    });
    at_start_of_tick(&mut app, move |world| spawn_spread(world, air, stone));

    let mut lit: Vec<(ColumnPos, usize)> = Vec::new();
    for tick in 0..400 {
        let (idle, columns) = at_start_of_tick(&mut app, |world| {
            let columns: Vec<ColumnPos> = world
                .query_filtered::<&SectionPos, With<BlockLight>>()
                .iter(world)
                .map(|pos| ColumnPos::from(*pos))
                .collect();
            (world.resource::<LightLink>().is_idle(), columns)
        });
        if !idle {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        for column in columns {
            if !lit.iter().any(|(seen, _)| *seen == column) {
                lit.push((column, tick));
            }
        }
        if lit.len() == SPREAD.len() {
            break;
        }
    }

    assert_eq!(
        lit.len(),
        SPREAD.len(),
        "every column was lit eventually, got {lit:?}"
    );
    let origin = ColumnPos::new(0, 0);
    let mut by_distance: Vec<(i32, usize, ColumnPos)> = lit
        .iter()
        .map(|(column, tick)| (column.distance_squared(origin), *tick, *column))
        .collect();
    by_distance.sort();
    assert!(
        by_distance.windows(2).all(|pair| pair[0].1 <= pair[1].1),
        "a nearer column is never lit later than a farther one, got {by_distance:?}"
    );
}

#[test]
fn the_dimension_lights_its_columns_and_sends_what_changed() {
    a_placed_torch_lights_its_neighbourhood();
    a_dimension_without_a_sky_publishes_none();
    a_torch_sends_one_delta_carrying_only_the_rows_it_changed();
    a_column_no_client_holds_gets_no_delta();
    the_column_under_the_player_is_lit_before_the_far_ones();
}
