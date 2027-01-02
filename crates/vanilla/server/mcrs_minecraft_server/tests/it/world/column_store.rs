use std::collections::HashSet;
use std::time::{Duration, Instant};

use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{IntoScheduleConfigs, ResMut, Resource};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_dimension_job_fixtures::{JobPoint, TickEndJobs};
use mcrs_minecraft_engine_bus::{ColumnChange, ColumnVersion, OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_column_lifecycle::{LOADING_RINGS, SimulationDistance};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimensionTypeConfig};
use mcrs_minecraft_engine_edge::MuxerLink;
use mcrs_minecraft_engine_section::{ColumnIndex, SectionStage};
use mcrs_minecraft_engine_session::{ChunkTrackingView, PlayerSession, SentChunkView};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::chunk::LightData;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLevelChunkWithLight;
use mcrs_minecraft_protocol_clientbound::light_codec::{ColumnLight, RowLight, unpack_light_data};
use mcrs_minecraft_wire::{Decode, VarInt};
use mcrs_voxel::{BlockPos, ColumnPos};
use rustc_hash::FxHashMap;

use crate::host_app::{self, PlayServer, label_of, player_of, sent_to};
use crate::world::persistence::{block_at, block_in, landed};
use crate::world::world_server::{
    OVERWORLD, WorldServer, admit_viewer, block_state, dimension_of, in_dimension, in_dimension_to,
    place, tick_until, wait_for_generation,
};

const PATIENCE: Duration = Duration::from_secs(120);

fn server() -> (App, Entity) {
    server_with(|_| {})
}

fn server_with(extend: fn(&mut App)) -> (App, Entity) {
    let mut app = WorldServer {
        worlds: mcrs_minecraft_engine_world::WorldPlacement::Thread,
        extend,
        ..WorldServer::default()
    }
    .start();
    let label = label_of(&app, OVERWORLD);
    wait_for_generation(&mut app, label);
    (app, label)
}

pub(crate) struct Client {
    session: PlayerSession,
    held: HashSet<ColumnPos>,
}

impl Client {
    pub(crate) fn new(session: PlayerSession) -> Self {
        Self {
            session,
            held: HashSet::new(),
        }
    }

    pub(crate) fn receive(&mut self, app: &mut App, packets: &[OutboundPlayerPacket]) {
        app.world_mut()
            .resource_mut::<MuxerLink>()
            .acknowledge_batch(self.session, 64.0);
        for packet in sent_to(self.session, packets.to_vec()) {
            match packet {
                PacketPayload::ChunkLoad { column, .. } => {
                    self.held.insert(column);
                }
                PacketPayload::ChunkUnload(forget) => {
                    self.held.remove(&ColumnPos::new(forget.x, forget.z));
                }
                _ => {}
            }
        }
    }

    pub(crate) fn holds_whole_view(&self, view: Option<ChunkTrackingView>) -> bool {
        let Some(view) = view else {
            return false;
        };
        let mut whole = true;
        view.each_column(|column| whole &= self.held.contains(&column));
        whole
    }
}

pub(crate) fn sent_view(world: &mut World, session: PlayerSession) -> Option<ChunkTrackingView> {
    let player = player_of(world, session)?;
    world.get::<SentChunkView>(player)?.0
}

fn tick_until_sent(
    app: &mut App,
    label: Entity,
    client: &mut Client,
    what: &str,
    sent: impl Fn(&Client, Option<ChunkTrackingView>) -> bool,
    broken: fn(&mut World) -> Option<&'static str>,
) {
    let deadline = Instant::now() + PATIENCE;
    let session = client.session;
    loop {
        let (broken, view) = in_dimension_to(
            app,
            label,
            JobPoint::TickEnd,
            move |world| (broken(world), sent_view(world, session)),
            |app, packets| client.receive(app, packets),
        );
        assert_eq!(broken, None);
        if sent(client, view) {
            return;
        }
        assert!(Instant::now() < deadline, "{what} never happened");
    }
}

fn stand_at(app: &mut App, label: Entity, session: PlayerSession, x: f64) {
    in_dimension(app, label, JobPoint::TickStart, move |world| {
        let player = player_of(world, session).expect("the player is in the world");
        world
            .get_mut::<Transform>(player)
            .expect("the player stands somewhere")
            .translation
            .x = x;
    });
}

fn holds_column(world: &mut World, column: ColumnPos) -> bool {
    let dimension = dimension_of(world);
    world
        .get::<ColumnIndex>(dimension)
        .is_some_and(|index| index.contains_key(&column))
}

#[test]
fn a_change_survives_the_column_going_cold_and_coming_back() {
    let (mut app, label) = server();
    let glowstone = block_state(&app, "minecraft:glowstone");
    let session = admit_viewer(&mut app, label, DVec3::new(8.5, 100.0, 8.5), 2);
    let pos = BlockPos::new(8, 120, 8);
    let column = ColumnPos::new(0, 0);

    tick_until_sent(
        &mut app,
        label,
        &mut Client::new(session),
        "the column was sent",
        |client, _| client.held.contains(&column),
        |_| None,
    );
    assert_ne!(block_in(&mut app, label, pos), Some(glowstone));
    place(&mut app, label, session, pos, glowstone);
    tick_until(&mut app, label, "the block was placed", move |world| {
        let dimension = dimension_of(world);
        block_at(world, dimension, pos) == Some(glowstone)
    });

    stand_at(&mut app, label, session, 16.0 * 40.0);
    tick_until(&mut app, label, "the column unloaded", move |world| {
        !holds_column(world, column)
    });
    stand_at(&mut app, label, session, 8.5);
    landed(&mut app, label, pos);
    assert_eq!(
        block_in(&mut app, label, pos),
        Some(glowstone),
        "the column came back from the generator, not from the data layer"
    );
}

#[derive(Resource, Default)]
struct Published(Vec<PublishedColumn>);

enum PublishedColumn {
    Version(ColumnVersion),
    Light(ColumnPos, LightData<'static>),
    Block(ColumnPos),
}

#[derive(Clone)]
struct CapturePublished;

impl Plugin for CapturePublished {
    fn build(&self, app: &mut App) {
        app.init_resource::<Published>()
            .add_systems(Last, capture_published.before(TickEndJobs));
    }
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
    let mut app = host_app::make_host_app();
    app.add_dimension_plugin(CapturePublished);
    let mut server = PlayServer::start(app, &[], 0);
    let dim = server.dim;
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
    let (mut app, label) = server_with(|app| {
        app.add_dimension_plugin(CapturePublished)
            .add_dimension_plugin(|app: &mut App| {
                app.insert_resource(SimulationDistance {
                    horizontal: 1,
                    vertical: u8::MAX,
                });
            });
    });
    let session = admit_viewer(&mut app, label, DVec3::new(8.5, 100.0, 8.5), 5);
    let rows = in_dimension(&mut app, label, JobPoint::TickStart, |world| {
        world
            .query::<&DimensionTypeConfig>()
            .single(world)
            .expect("the dimension's shape")
            .section_count as usize
            + 2
    });

    let mut client = Client::new(session);
    the_view_is_sent_whole_without_loading_past_the_hot_area(&mut app, label, &mut client);
    columns_that_turn_hot_send_no_light_their_viewers_hold(&mut app, label, &mut client, rows);
}

const LOADED_REACH: i32 = 2 + LOADING_RINGS;

fn loaded_past_the_hot_area(world: &mut World) -> bool {
    let dimension = dimension_of(world);
    world.get::<ColumnIndex>(dimension).is_some_and(|index| {
        index
            .keys()
            .any(|column| column.x.abs().max(column.z.abs()) > LOADED_REACH)
    })
}

fn the_view_is_sent_whole_without_loading_past_the_hot_area(
    app: &mut App,
    label: Entity,
    client: &mut Client,
) {
    tick_until_sent(
        app,
        label,
        client,
        "the whole view was sent",
        Client::holds_whole_view,
        |world| {
            loaded_past_the_hot_area(world)
                .then_some("a column past the hot area was loaded into the dimension")
        },
    );
    let session = client.session;
    let view = in_dimension(app, label, JobPoint::TickEnd, move |world| {
        sent_view(world, session)
    })
    .expect("the view was applied");
    assert!(
        i32::from(view.distance) > LOADED_REACH,
        "the view reaches past the loaded columns"
    );

    let late = admit_viewer(app, label, DVec3::new(8.5, 100.0, 8.5), 5);
    tick_until_sent(
        app,
        label,
        &mut Client::new(late),
        "the late view was sent",
        Client::holds_whole_view,
        |world| {
            let generating = world
                .query::<&SectionStage>()
                .iter(world)
                .any(|stage| *stage == SectionStage::Generating);
            if generating {
                return Some("a column the data layer holds was generated again");
            }
            loaded_past_the_hot_area(world)
                .then_some("a cold column was loaded instead of sent from the data layer")
        },
    );
}

fn columns_that_turn_hot_send_no_light_their_viewers_hold(
    app: &mut App,
    label: Entity,
    client: &mut Client,
    rows: usize,
) {
    for step in 1..=4 {
        stand_at(app, label, client.session, 8.5 + 16.0 * f64::from(step));
        tick_until_sent(
            app,
            label,
            client,
            "the moved view was sent",
            Client::holds_whole_view,
            |_| None,
        );
        for _ in 0..40 {
            let packets = host_app::tick(app);
            client.receive(app, &packets);
        }
    }

    let published = in_dimension(app, label, JobPoint::TickEnd, |world| {
        std::mem::take(&mut world.resource_mut::<Published>().0)
    });
    let lit = published
        .iter()
        .filter(|entry| matches!(entry, PublishedColumn::Light(..)))
        .count();
    assert_eq!(
        light_updates_changing_nothing(rows, &published),
        0,
        "of {lit} light updates, some repeated the light that the viewers held"
    );
    assert_eq!(
        light_updates_without_a_block_change(&published),
        [],
        "a column goes out with its final light, so only a changed block changes it"
    );
}
