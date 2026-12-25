use std::time::{Duration, Instant};

use bevy_app::{App, Last};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, Messages};
use bevy_ecs::prelude::{ResMut, Resource};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_bus::{ColumnChange, ColumnVersion, PacketPayload};
use mcrs_minecraft_engine_column_lifecycle::{LOADING_RINGS, SimulationDistance};
use mcrs_minecraft_engine_dimension::DimensionTypeConfig;
use mcrs_minecraft_engine_edge::{ColumnViews, MuxerLink};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_section::{ColumnIndex, SectionStage};
use mcrs_minecraft_engine_session::{PlayerSession, SentChunkView};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::chunk::LightData;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLevelChunkWithLight;
use mcrs_minecraft_protocol_clientbound::light_codec::{ColumnLight, RowLight, unpack_light_data};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, ColumnPos};
use rustc_hash::FxHashMap;

use crate::host_app::{self, PlayServer, label_of, world as dimension_world};
use crate::world::persistence::block_at;
use crate::world::world_server::{
    OVERWORLD, WorldServer, block_state, dimension_of, spawn_viewer, tick_until,
    wait_for_generation,
};

const PATIENCE: Duration = Duration::from_secs(120);

fn server() -> (App, Entity) {
    let mut app = WorldServer {
        worlds: mcrs_minecraft_engine_world::WorldPlacement::Thread,
        ..WorldServer::default()
    }
    .start();
    let label = label_of(&app, OVERWORLD);
    wait_for_generation(&mut app, label);
    (app, label)
}

fn tick_until_sent(
    app: &mut App,
    label: Entity,
    session: PlayerSession,
    what: &str,
    sent: impl Fn(&ColumnViews) -> bool,
    check: impl Fn(&mut World),
) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        check(dimension_world(app, label));
        let mut link = app.world_mut().resource_mut::<MuxerLink>();
        link.acknowledge_batch(session, 64.0);
        let stage = link.inline_stage().expect("the views run inline");
        if sent(stage.views()) {
            return;
        }
        assert!(Instant::now() < deadline, "{what} never happened");
        host_app::tick(app);
    }
}

fn holds_whole_view(views: &ColumnViews, session: PlayerSession) -> bool {
    let Some(view) = views.view(session) else {
        return false;
    };
    let mut whole = true;
    view.each_column(|column| whole &= views.holds(session, column));
    whole
}

fn holds_column(world: &mut World, dimension: Entity, column: ColumnPos) -> bool {
    world
        .get::<ColumnIndex>(dimension)
        .is_some_and(|index| index.contains_key(&column))
}

#[test]
fn a_change_survives_the_column_going_cold_and_coming_back() {
    let (mut app, label) = server();
    let sub_app = host_app::sub_app(&mut app, label);
    sub_app.init_resource::<Published>();
    sub_app.add_systems(Last, capture_published);
    let glowstone = block_state(&app, "minecraft:glowstone");
    let chest = block_state(&app, "minecraft:chest");
    let world = dimension_world(&mut app, label);
    let dimension = dimension_of(world);
    let session = PlayerSession(1);
    let player = spawn_viewer(world, session, DVec3::new(8.5, 100.0, 8.5), 2);
    let pos = BlockPos::new(8, 120, 8);
    let column = ColumnPos::new(0, 0);

    tick_until_sent(
        &mut app,
        label,
        session,
        "the column was sent",
        |views| views.holds(session, column),
        |_| {},
    );
    let world = dimension_world(&mut app, label);
    assert_ne!(block_at(world, dimension, pos), Some(glowstone));
    let chest_pos = BlockPos::new(9, 120, 8);
    for (pos, state) in [(pos, glowstone), (chest_pos, chest)] {
        world
            .resource_mut::<Messages<BlockSetRequest>>()
            .write(BlockSetRequest {
                flags: BlockUpdateFlags::all(),
                recursion_left: BlockSetRequest::RECURSION_LIMIT,
                ..BlockSetRequest::set(dimension, pos, state)
            });
    }
    tick_until(&mut app, label, "the block was placed", |world| {
        block_at(world, dimension, pos) == Some(glowstone)
    });

    let moved = |app: &mut App, x: f64| {
        let world = dimension_world(app, label);
        world
            .get_mut::<Transform>(player)
            .expect("the player stands somewhere")
            .translation
            .x = x;
    };
    moved(&mut app, 16.0 * 40.0);
    tick_until(&mut app, label, "the column unloaded", |world| {
        !holds_column(world, dimension, column)
    });
    dimension_world(&mut app, label).insert_resource(Published::default());
    moved(&mut app, 8.5);
    tick_until(&mut app, label, "the column loaded again", |world| {
        block_at(world, dimension, pos).is_some()
    });
    assert_eq!(
        block_at(dimension_world(&mut app, label), dimension, pos),
        Some(glowstone),
        "the column came back from the generator, not from the data layer"
    );
    tick_until(&mut app, label, "the column was sent again", |world| {
        world.resource::<Published>().0.iter().any(|entry| {
            matches!(entry, PublishedColumn::Version(version)
                    if version.column == column
                        && names_a_block_entity(version, chest_pos, BlockEntityType::Chest))
        })
    });
}

fn names_a_block_entity(version: &ColumnVersion, pos: BlockPos, kind: BlockEntityType) -> bool {
    let mut packet = &version.packet[..];
    VarInt::decode(&mut packet).expect("the version starts with its packet id");
    let chunk =
        ClientboundLevelChunkWithLight::decode(&mut packet).expect("the version is a chunk packet");
    chunk.chunk_data.block_entities.iter().any(|entry| {
        entry.kind == kind
            && i32::from(entry.y) == pos.y
            && entry.packed_xz == (((pos.x & 15) << 4) | (pos.z & 15)) as i8
    })
}

#[derive(Resource, Default)]
struct Published(Vec<PublishedColumn>);

enum PublishedColumn {
    Version(ColumnVersion),
    Light(ColumnPos, LightData<'static>),
    Block(ColumnPos),
}

fn capture_published(
    mut versions: MessageReader<ColumnVersion>,
    mut changes: MessageReader<ColumnChange>,
    mut published: ResMut<Published>,
) {
    for version in versions.read() {
        published.0.push(PublishedColumn::Version(version.clone()));
    }
    for change in changes.read() {
        match &change.payload {
            PacketPayload::LightUpdate(update) => published.0.push(PublishedColumn::Light(
                change.column,
                update.light_data.clone(),
            )),
            PacketPayload::BlockUpdate(_) | PacketPayload::SectionBlocksUpdate(_) => {
                published.0.push(PublishedColumn::Block(change.column));
            }
            _ => {}
        }
    }
}

#[test]
fn a_dimension_without_a_generator_streams_every_column_of_a_view() {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    let dim = server.dim;
    let sub_app = host_app::sub_app(&mut server.app, dim);
    sub_app.init_resource::<Published>();
    sub_app.add_systems(Last, capture_published);
    server.join(Uuid::from_u128(1), "player");

    tick_until(
        &mut server.app,
        dim,
        "the stream of every column of the view",
        |world| {
            let published = &world.resource::<Published>().0;
            ColumnPos::new(0, 0).square(2).all(|column| {
                published.iter().any(|entry| {
                    matches!(entry, PublishedColumn::Version(version) if version.column == column)
                })
            })
        },
    );
}

fn light_rows(light: &ColumnLight) -> impl Iterator<Item = RowLight<'_>> {
    light.rows().flatten()
}

fn light_updates_changing_nothing(rows: usize, published: &[PublishedColumn]) -> usize {
    let mut held: FxHashMap<ColumnPos, Vec<[u8; 2048]>> = FxHashMap::default();
    let mut changing_nothing = 0;
    for entry in published {
        match entry {
            PublishedColumn::Version(version) => {
                let mut packet = &version.packet[..];
                VarInt::decode(&mut packet).expect("the version starts with its packet id");
                let chunk = ClientboundLevelChunkWithLight::decode(&mut packet)
                    .expect("the version is a chunk packet");
                let light = unpack_light_data(chunk.light_data, rows).expect("the light unpacks");
                let rows = light_rows(&light)
                    .map(|row| match row {
                        RowLight::Filled(chunk) => chunk.0,
                        RowLight::Unchanged | RowLight::Empty => [0; 2048],
                    })
                    .collect();
                held.insert(version.column, rows);
            }
            PublishedColumn::Light(column, data) => {
                let update = unpack_light_data(data.clone(), rows).expect("the update unpacks");
                let Some(held) = held.get_mut(column) else {
                    continue;
                };
                let mut changed = false;
                for (row, next) in held.iter_mut().zip(light_rows(&update)) {
                    let next = match next {
                        RowLight::Unchanged => continue,
                        RowLight::Empty => [0; 2048],
                        RowLight::Filled(chunk) => chunk.0,
                    };
                    changed |= *row != next;
                    *row = next;
                }
                if !changed {
                    changing_nothing += 1;
                }
            }
            PublishedColumn::Block(_) => {}
        }
    }
    changing_nothing
}

fn light_updates_without_a_block_change(published: &[PublishedColumn]) -> Vec<ColumnPos> {
    let changed: Vec<ColumnPos> = published
        .iter()
        .filter_map(|entry| match entry {
            PublishedColumn::Block(column) => Some(*column),
            _ => None,
        })
        .collect();
    let mut held = Vec::new();
    let mut unprompted = Vec::new();
    for entry in published {
        match entry {
            PublishedColumn::Version(version) => held.push(version.column),
            PublishedColumn::Light(column, _)
                if held.contains(column)
                    && !column.square(1).any(|near| changed.contains(&near)) =>
            {
                unprompted.push(*column);
            }
            PublishedColumn::Light(..) | PublishedColumn::Block(_) => {}
        }
    }
    unprompted
}

#[test]
fn a_view_wider_than_the_hot_area_is_sent_whole_and_moves_without_repeating_light() {
    let (mut app, label) = server();
    let sub_app = host_app::sub_app(&mut app, label);
    sub_app.init_resource::<Published>();
    sub_app.add_systems(Last, capture_published);
    let world = dimension_world(&mut app, label);
    world.insert_resource(SimulationDistance {
        horizontal: 1,
        vertical: u8::MAX,
    });
    let rows = world
        .query::<&DimensionTypeConfig>()
        .single(world)
        .expect("the dimension's shape")
        .section_count as usize
        + 2;
    let dimension = dimension_of(world);
    let session = PlayerSession(1);
    let player = spawn_viewer(world, session, DVec3::new(8.5, 100.0, 8.5), 5);

    the_view_is_sent_whole_without_loading_past_the_hot_area(
        &mut app, label, dimension, session, player,
    );
    columns_that_turn_hot_send_no_light_their_viewers_hold(&mut app, label, session, player, rows);
}

fn the_view_is_sent_whole_without_loading_past_the_hot_area(
    app: &mut App,
    label: Entity,
    dimension: Entity,
    session: PlayerSession,
    player: Entity,
) {
    let loaded_reach = 2 + LOADING_RINGS;
    let loaded_past_the_hot_area = |world: &mut World| {
        world.get::<ColumnIndex>(dimension).is_some_and(|index| {
            index
                .keys()
                .any(|column| column.x.abs().max(column.z.abs()) > loaded_reach)
        })
    };

    tick_until_sent(
        app,
        label,
        session,
        "the whole view was sent",
        |views| holds_whole_view(views, session),
        |world| {
            assert!(
                !loaded_past_the_hot_area(world),
                "a column past the hot area was loaded into the dimension"
            );
        },
    );
    let view = dimension_world(app, label)
        .get::<SentChunkView>(player)
        .and_then(|sent| sent.0)
        .expect("the view was applied");
    assert!(
        i32::from(view.distance) > loaded_reach,
        "the view reaches past the loaded columns"
    );

    let world = dimension_world(app, label);
    let late = PlayerSession(2);
    spawn_viewer(world, late, DVec3::new(8.5, 100.0, 8.5), 5);
    tick_until_sent(
        app,
        label,
        late,
        "the late view was sent",
        |views| holds_whole_view(views, late),
        |world| {
            let generating = world
                .query::<&SectionStage>()
                .iter(world)
                .any(|stage| *stage == SectionStage::Generating);
            assert!(
                !generating,
                "a column the data layer holds was generated again"
            );
            assert!(
                !loaded_past_the_hot_area(world),
                "a cold column was loaded instead of sent from the data layer"
            );
        },
    );
}

fn columns_that_turn_hot_send_no_light_their_viewers_hold(
    app: &mut App,
    label: Entity,
    session: PlayerSession,
    player: Entity,
    rows: usize,
) {
    for step in 1..=4 {
        dimension_world(app, label)
            .get_mut::<Transform>(player)
            .expect("the player stands somewhere")
            .translation
            .x = 8.5 + 16.0 * f64::from(step);
        tick_until_sent(
            app,
            label,
            session,
            "the moved view was sent",
            |views| holds_whole_view(views, session),
            |_| {},
        );
        for _ in 0..40 {
            host_app::tick(app);
        }
    }

    let published = &dimension_world(app, label).resource::<Published>().0;
    let lit = published
        .iter()
        .filter(|entry| matches!(entry, PublishedColumn::Light(..)))
        .count();
    assert_eq!(
        light_updates_changing_nothing(rows, published),
        0,
        "of {lit} light updates, some repeated the light that the viewers held"
    );
    assert_eq!(
        light_updates_without_a_block_change(published),
        [],
        "a column goes out with its final light, so only a changed block changes it"
    );
}
