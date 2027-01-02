use crate::mock_connection::placed_at;
use crate::mock_connection::{bring_client_to, make_mock_raw_connection};
use crate::world::world_server::tick_until;
use mcrs_minecraft_engine_block::BlockBreakPlugin;
use mcrs_minecraft_engine_bus::{
    ColumnRequest, OutboundPlayerPacket, PacketPayload, PacketTarget, SubscriptionId,
};
use mcrs_minecraft_engine_column_streams::LiveColumnsPlugin;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::server_side_connection_event::Join;
use mcrs_minecraft_engine_shared::{
    DefaultOpLevel, GameProfile, InboundPlayerDespawn, InboundPlayerPacket, InboundPlayerSpawn,
    OpList, OpListEntry, PersistedSnapshot, PlayerOpLevel,
};
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_player_file_fixtures::test_profile;
use mcrs_minecraft_resource::ResourceKeyBuf;
use std::collections::HashMap;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant as WallInstant};

use bevy_app::{App, Last, Plugin, PluginsState, SubApp, TaskPoolPlugin};
use bevy_asset::AssetPlugin;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::Schedule;
use bevy_ecs::system::{Command, Query, Res};
use bevy_ecs::world::World;
use bevy_math::{DVec3, Vec2};
use bevy_state::app::{AppExtStates, StatesPlugin};
use bevy_state::prelude::NextState;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bytes::Bytes;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_damage::{HealthState, HurtTimersState};
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobAnswer, JobPoint};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_bridge::{
    BridgeFrames, DimInputs, DimInputsPlugin, DisconnectProtocolPlugin, HostAnchorRef, Latency,
    OutboundFlush, OutboundQueue, PendingConnections, SessionBundle, SessionConnection,
    run_pending_flush,
};
use mcrs_minecraft_engine_cells::{DimCells, DimCellsPlugin, DimSubAppHandle};
use mcrs_minecraft_engine_channel::{JoinPose, PrepareJoin, ToDim};
use mcrs_minecraft_engine_column_streams::ColumnRequests as StreamRequests;
use mcrs_minecraft_engine_connection::BridgeTelemetry;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, LevelEntropy};
use mcrs_minecraft_engine_dimensions::{
    DimensionAction, DimensionOrder, DimensionOrders, StartList,
};
use mcrs_minecraft_engine_edge::{Answers, TabListPlugin, deliver_answers};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_generation::ColumnRequests;
use mcrs_minecraft_engine_health::{Dying, Health, HealthRequest, HurtTimers};
use mcrs_minecraft_engine_login::ConfigurationStep;
use mcrs_minecraft_engine_packet_events::{PacketDispatcher, Received};
use mcrs_minecraft_engine_physics_fixtures::INERT_BLOCK_TABLES;
use mcrs_minecraft_engine_player_state::{EntityTeleportRequest, TeleportSync};
use mcrs_minecraft_engine_section::ColumnIndex;
use mcrs_minecraft_engine_server::open_dimensions;
use mcrs_minecraft_engine_server::take_dim_outputs;
use mcrs_minecraft_engine_session::{
    Owner, Place, PlayerSession, PlayerSessionCounter, Session, SessionAnchors, SessionPlacement,
};
use mcrs_minecraft_engine_tick::{PaceEdit, TickPace};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_heightmap::SurfaceHeightmap;
use mcrs_minecraft_light_engine::block_light::{BlockLightRegistry, block_light_registry};
use mcrs_minecraft_motion_state::{Rotation, Transform};
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{CompressionThreshold, Packet, record_packets};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerLoaded;
use mcrs_minecraft_save::StartDimension;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_worldgen_flat::FlatWorldgenPlugin;
use mcrs_minecraft_wire::{Decode, Encode, VarInt};
use mcrs_voxel::ColumnPos;

pub fn add_assets(app: &mut App) {
    let roots = mcrs_minecraft_assets::packs::PackRoots {
        assets: std::fs::canonicalize("../../../..")
            .unwrap()
            .join("assets")
            .display()
            .to_string(),
        vanilla: mcrs_minecraft_client_jar::installed_vanilla()
            .expect("the vanilla data pack is installed")
            .clone(),
    };
    let layering = mcrs_minecraft_assets::packs::PackLayering {
        local_packs: vec!["mcrs".to_owned(), "beta".to_owned()],
        builtin: mcrs_minecraft_worldgen_builtin::asset,
    };
    mcrs_minecraft_assets::packs::register_pack_sources(app, &roots, &layering);
    app.add_plugins(AssetPlugin {
        watch_for_changes_override: Some(false),
        file_path: roots.assets,
        ..Default::default()
    });
}

pub fn make_host_app() -> App {
    let mut app = make_bare_host_app();
    app.add_plugins((LiveColumnsPlugin, BlockBreakPlugin, INERT_BLOCK_TABLES));
    app
}

pub fn make_bare_host_app() -> App {
    let mut app = App::new();
    app.add_plugins(TaskPoolPlugin {
        task_pool_options: bevy_app::TaskPoolOptions::with_num_threads(2),
    });
    add_assets(&mut app);
    app.add_plugins(TimePlugin);
    app.insert_resource(Time::<Fixed>::from_hz(20.0));
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.add_plugins(StatesPlugin);
    app.init_state::<AppState>();

    app.add_message::<OutboundPlayerPacket>();
    app.add_message::<InboundPlayerDespawn>();
    app.init_resource::<SessionAnchors>();
    app.add_schedule(Schedule::new(OutboundFlush));
    app.register_required_components::<ServerSideConnection, OutboundQueue>();
    app.init_resource::<BridgeTelemetry>();
    app.init_resource::<BridgeFrames>();
    app.init_resource::<mcrs_minecraft_engine_connection::TickWake>();
    app.init_resource::<PendingConnections>();

    app.add_plugins(DimCellsPlugin);
    app.add_plugins(FlatWorldgenPlugin);
    app.add_plugins(DimInputsPlugin);
    app.add_plugins(TabListPlugin);
    app.add_plugins(DisconnectProtocolPlugin);
    app.insert_resource(CompressionThreshold(-1));
    app.insert_resource(LevelEntropy(0));
    app.insert_resource(mcrs_minecraft_random::WorldSeed(0));
    app.insert_resource(crate::support::selected_packs());
    crate::support::insert_registries(&mut app);

    app
}

pub fn enable_lighting(app: &mut App) {
    app.add_plugins(LightingPlugin);
    let blocks = app.world().resource::<Blocks>().clone();
    app.insert_resource(BlockLightRegistry(block_light_registry(&blocks)));
}

pub fn finish(app: &mut App) {
    if matches!(
        app.plugins_state(),
        PluginsState::Adding | PluginsState::Ready
    ) {
        app.finish();
        app.cleanup();
    }
}

pub fn drive_to_playing(app: &mut App) {
    finish(app);
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    app.update();
}

#[derive(Component)]
struct Unanswered;

pub fn order_dimension(app: &mut App, id: &str, action: DimensionAction) {
    let world = app.world_mut();
    let request = world.spawn(Unanswered).id();
    world
        .resource_mut::<DimensionOrders>()
        .0
        .push(DimensionOrder {
            request,
            key: id
                .parse()
                .expect("a test dimension id is a valid identifier"),
            action,
        });
}

pub fn orders_are_answered(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut unanswered = world.query_filtered::<(), With<Unanswered>>();
    unanswered.iter(world).next().is_none()
}

pub fn enqueue_spawn(app: &mut App, id: &str, dimension_type: &str) {
    let template = crate::support::flat_template(dimension_type);
    order_dimension(app, id, DimensionAction::Create(Box::new(template)));
}

pub fn carry_out_orders_until(app: &mut App, done: impl Fn(&mut App) -> bool) {
    let deadline = WallInstant::now() + Duration::from_secs(60);
    while !done(app) {
        assert!(
            WallInstant::now() < deadline,
            "the orders of the dimensions never ended"
        );
        app.world_mut().run_schedule(Last);
        open_dimensions(app);
        std::thread::yield_now();
    }
}

pub fn materialise_sub_apps(app: &mut App, dimensions: &[(&str, &str)]) {
    if !app.world().contains_resource::<StartList>() {
        let listed = dimensions.iter().map(|(id, _)| {
            let key = id
                .parse()
                .expect("a test dimension id is a valid identifier");
            (key, StartDimension::default())
        });
        app.insert_resource(StartList::new([], listed.collect()));
    }
    for (id, dimension_type) in dimensions {
        enqueue_spawn(app, id, dimension_type);
    }
    spawn_enqueued(app);
}

pub fn spawn_enqueued(app: &mut App) {
    finish(app);
    carry_out_orders_until(app, orders_are_answered);
}

pub fn sub_app(app: &mut App, label: Entity) -> &mut SubApp {
    app.world_mut()
        .resource_mut::<DimCells>()
        .into_inner()
        .cell_sub_apps_mut(label)
        .expect("the dimension is running")
}

pub fn world(app: &mut App, label: Entity) -> &mut World {
    sub_app(app, label).world_mut()
}

fn has_heightmaps(world: &mut World, column: ColumnPos) -> bool {
    let slot = world
        .query::<&ColumnIndex>()
        .single(world)
        .ok()
        .and_then(|index| index.get(&column))
        .map(|slot| slot.entity);
    slot.is_some_and(|entity| world.get::<SurfaceHeightmap>(entity).is_some())
}

pub fn want_column(world: &mut World, column: ColumnPos) {
    world
        .resource_mut::<StreamRequests>()
        .0
        .push(ColumnRequest::Want {
            column,
            subscription: SubscriptionId::default(),
        });
}

pub fn leave_missing_columns_unanswered(app: &mut App, label: Entity) {
    app.world_mut().entity_mut(label).remove::<ColumnRequests>();
}

pub fn sub_apps(app: &mut App) -> Vec<&mut SubApp> {
    app.world_mut()
        .resource_mut::<DimCells>()
        .into_inner()
        .sub_apps_mut()
        .collect()
}

pub fn label_of(app: &App, dimension: &str) -> Entity {
    app.world()
        .try_query::<(Entity, &DimSubAppHandle, &ResourceKeyBuf<Dimension>)>()
        .expect("a dimension was spawned")
        .iter(app.world())
        .find(|(_, _, key)| key.as_str() == dimension)
        .map_or_else(
            || panic!("{dimension} was spawned"),
            |(entity, _, _)| entity,
        )
}

pub fn join(
    app: &mut App,
    label: Entity,
    dimensions: Arc<[ResourceKeyBuf<Dimension>]>,
) -> ClientboundLogin {
    let host_anchor = app.world_mut().spawn_empty().id();
    let session = app
        .world_mut()
        .resource_mut::<PlayerSessionCounter>()
        .next(|_| false);
    app.world_mut()
        .entity_mut(host_anchor)
        .insert(SessionBundle::placed(
            session,
            placed_at(Place::Joining(label)),
        ));
    let sent = app.world_mut().resource_mut::<DimInputs>().send_control(
        label,
        ToDim::Spawn(InboundPlayerSpawn {
            session: PlayerSession(session.0),
            profile: GameProfile {
                id: Uuid::new_v4(),
                ..test_profile()
            },
            snapshot: crate::support::joining_snapshot(
                DVec3::new(0.0, 64.0, 0.0),
                Vec2::ZERO,
                Some(crate::support::client_info_with_view_distance(12)),
            ),
            dimensions,
        }),
    );
    assert!(sent, "the dimension takes input");

    for _ in 0..2 {
        app.update();
        take_dim_outputs(app.world_mut());
    }
    app.world_mut()
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .find_map(|packet| match packet.data {
            PacketPayload::PlayerLogin(login) => Some(*login),
            _ => None,
        })
        .expect("a login is sent")
}

pub struct PlayServer {
    pub app: App,
    pub dim: Entity,
    dimensions: Vec<ResourceKeyBuf<Dimension>>,
    report: mpsc::Sender<PlayerReport>,
    reports: mpsc::Receiver<PlayerReport>,
    players: HashMap<ResourceKeyBuf<Dimension>, Vec<SeenPlayer>>,
}

#[derive(Clone, Copy)]
pub struct SeenPlayer {
    session: PlayerSession,
    pub entity: Entity,
    pub transform: Transform,
    pub game_mode: Option<GameMode>,
}

enum PlayerReport {
    Held(ResourceKeyBuf<Dimension>, Vec<SeenPlayer>),
    Left(ResourceKeyBuf<Dimension>, PlayerSession),
}

#[derive(Resource, Clone)]
struct ReportDepartures {
    dimension: ResourceKeyBuf<Dimension>,
    reports: mpsc::Sender<PlayerReport>,
}

impl Plugin for ReportDepartures {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_observer(report_departure);
    }
}

fn report_departure(left: On<Remove<Player>>, owners: Query<&Owner>, to: Res<ReportDepartures>) {
    if let Ok(owner) = owners.get(left.entity) {
        let report = PlayerReport::Left(to.dimension.clone(), owner.0);
        let _ = to.reports.send(report);
    }
}

fn report_players(
    world: &mut World,
    dimension: ResourceKeyBuf<Dimension>,
    reports: &mpsc::Sender<PlayerReport>,
) {
    let players = world
        .query_filtered::<(Entity, &Owner, &Transform, Option<&PlayerGameMode>), With<Player>>()
        .iter(world)
        .map(|(entity, owner, transform, mode)| SeenPlayer {
            session: owner.0,
            entity,
            transform: *transform,
            game_mode: mode.map(|mode| mode.0),
        })
        .collect();
    let _ = reports.send(PlayerReport::Held(dimension, players));
}

impl PlayServer {
    pub fn freeze(&mut self) {
        let mut pace = TickPace::new(20);
        pace.edit(PaceEdit::Freeze);
        pace.begin_tick();
        self.app.insert_resource(pace.state());
        self.app.insert_resource(pace);
    }

    pub fn start(app: App, ops: &[(Uuid, u8)], default_level: u8) -> Self {
        let overworld = [("minecraft:overworld", "minecraft:overworld")];
        Self::start_in(app, &overworld, ops, default_level)
    }

    pub fn start_in(
        mut app: App,
        dimensions: &[(&str, &str)],
        ops: &[(Uuid, u8)],
        default_level: u8,
    ) -> Self {
        app.init_resource::<PlayerSessionCounter>();
        app.add_message::<InboundPlayerSpawn>();
        app.insert_resource(OpList::new(ops.iter().map(|&(uuid, level)| OpListEntry {
            uuid,
            name: "op".into(),
            level,
            bypasses_player_limit: false,
        })));
        app.insert_resource(DefaultOpLevel(PlayerOpLevel(default_level)));
        let (report, reports) = mpsc::channel();
        let mut reporting = Vec::new();
        for (id, _) in dimensions {
            let key: ResourceKeyBuf<Dimension> = id
                .parse()
                .expect("a test dimension id is a valid identifier");
            reporting.push(key.clone());
            app.add_dimension_plugin_to(
                key.clone(),
                ReportDepartures {
                    dimension: key.clone(),
                    reports: report.clone(),
                },
            );
            DimensionJobs::add_to(&mut app, key);
        }
        drive_to_playing(&mut app);
        materialise_sub_apps(&mut app, dimensions);
        let dim = label_of(&app, dimensions[0].0);
        Self {
            dimensions: reporting,
            report,
            reports,
            ..Self::over(app, dim)
        }
    }

    pub fn over(app: App, dim: Entity) -> Self {
        let (report, reports) = mpsc::channel();
        Self {
            app,
            dim,
            dimensions: Vec::new(),
            report,
            reports,
            players: HashMap::new(),
        }
    }

    pub fn leave_missing_columns_unanswered(&mut self, dim: Entity) {
        leave_missing_columns_unanswered(&mut self.app, dim);
    }

    pub fn land_stored_columns(&mut self, columns: impl IntoIterator<Item = ColumnPos>) {
        for column in columns {
            tick_until(
                &mut self.app,
                self.dim,
                "the landing of a column",
                |world| has_heightmaps(world, column),
            );
        }
    }

    pub fn connect(&mut self, anchor: Entity) -> (Entity, OutboundReceiver) {
        let (mut raw, mut outgoing) = make_mock_raw_connection();
        bring_client_to(ConnectionState::Game, &mut raw, &mut outgoing);
        let world = self.app.world_mut();
        let connection = world.get::<SessionConnection>(anchor).unwrap().entity();
        world
            .entity_mut(connection)
            .insert(ServerSideConnection { raw: Box::new(raw) });
        (connection, outgoing)
    }

    pub fn world(&mut self) -> &mut World {
        self.world_in(self.dim)
    }

    pub fn world_in(&mut self, dim: Entity) -> &mut World {
        world(&mut self.app, dim)
    }

    pub fn ticks(&mut self, anchor: Entity, n: usize) -> Vec<PacketPayload> {
        let session = self.session_of(anchor);
        let packets = self.ticks_all(n);
        session.map_or_else(Vec::new, |session| sent_to(session, packets))
    }

    pub fn at_tick_start<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> JobAnswer<R> {
        self.at_tick_start_in(self.dim, job)
    }

    pub fn at_tick_start_in<R: Send + 'static>(
        &self,
        dim: Entity,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> JobAnswer<R> {
        self.send_job(dim, JobPoint::TickStart, job)
    }

    pub fn at_tick_end_in<R: Send + 'static>(
        &self,
        dim: Entity,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> JobAnswer<R> {
        self.send_job(dim, JobPoint::TickEnd, job)
    }

    pub fn on_player<R: Send + 'static>(
        &self,
        anchor: Entity,
        job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
    ) -> JobAnswer<R> {
        self.on_player_in(self.dim, anchor, job)
    }

    pub fn on_player_in<R: Send + 'static>(
        &self,
        dim: Entity,
        anchor: Entity,
        job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
    ) -> JobAnswer<R> {
        let session = self.session_of(anchor).expect("the anchor has a session");
        self.at_tick_start_in(dim, move |world| {
            let player = player_of(world, session).expect("the player is in the dimension");
            job(world, player)
        })
    }

    pub fn join_to<R: Send + 'static>(
        &mut self,
        uuid: Uuid,
        name: &str,
        job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
    ) -> (Entity, Vec<PacketPayload>, R) {
        self.join_in_to(self.dim, uuid, name, job)
    }

    pub fn join_in_to<R: Send + 'static>(
        &mut self,
        dim: Entity,
        uuid: Uuid,
        name: &str,
        job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
    ) -> (Entity, Vec<PacketPayload>, R) {
        let anchor = self.admit(dim, uuid, name);
        let (packets, answer) = self.ticks_to_player_in(dim, anchor, 3, job);
        (anchor, packets, answer)
    }

    pub fn ticks_to_player<R: Send + 'static>(
        &mut self,
        anchor: Entity,
        n: usize,
        job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
    ) -> (Vec<PacketPayload>, R) {
        self.ticks_to_player_in(self.dim, anchor, n, job)
    }

    pub fn ticks_to_player_in<R: Send + 'static>(
        &mut self,
        dim: Entity,
        anchor: Entity,
        n: usize,
        job: impl FnOnce(&mut World, Entity) -> R + Send + 'static,
    ) -> (Vec<PacketPayload>, R) {
        let session = self.session_of(anchor).expect("the anchor has a session");
        let (packets, answer) = self.ticks_all_to_in(dim, n, move |world| {
            let player = player_of(world, session).expect("the player is in the dimension");
            job(world, player)
        });
        (sent_to(session, packets), answer)
    }

    pub fn ticks_to<R: Send + 'static>(
        &mut self,
        anchor: Entity,
        n: usize,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> (Vec<PacketPayload>, R) {
        let session = self.session_of(anchor);
        let (packets, answer) = self.ticks_all_to(n, job);
        let packets = session.map_or_else(Vec::new, |session| sent_to(session, packets));
        (packets, answer)
    }

    pub fn ticks_all_to<R: Send + 'static>(
        &mut self,
        n: usize,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> (Vec<OutboundPlayerPacket>, R) {
        self.ticks_all_to_in(self.dim, n, job)
    }

    pub fn ticks_all_to_in<R: Send + 'static>(
        &mut self,
        dim: Entity,
        n: usize,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> (Vec<OutboundPlayerPacket>, R) {
        let mut packets = self.ticks_all(n - 1);
        let answer = self.send_job(dim, JobPoint::TickEnd, job);
        packets.extend(self.ticks_all(1));
        (packets, answer.take().expect("the dimension ran its tick"))
    }

    fn send_job<R: Send + 'static>(
        &self,
        dim: Entity,
        point: JobPoint,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> JobAnswer<R> {
        let host = self.app.world();
        let key = host
            .get::<ResourceKeyBuf<Dimension>>(dim)
            .expect("the dimension has a key");
        host.resource::<DimensionJobs>()
            .send(key, point, job)
            .expect("the dimension runs the jobs of the test")
    }

    pub fn ticks_all(&mut self, n: usize) -> Vec<OutboundPlayerPacket> {
        let mut packets = Vec::new();
        for _ in 0..n {
            self.ask_for_players();
            packets.extend(tick(&mut self.app));
            self.take_player_reports();
        }
        packets
    }

    fn ask_for_players(&self) {
        let Some(jobs) = self.app.world().get_resource::<DimensionJobs>() else {
            return;
        };
        for dimension in &self.dimensions {
            let (key, reports) = (dimension.clone(), self.report.clone());
            jobs.send(dimension, JobPoint::TickEnd, move |world| {
                report_players(world, key, &reports);
            });
        }
    }

    fn take_player_reports(&mut self) {
        for report in self.reports.try_iter() {
            match report {
                PlayerReport::Held(dimension, players) => {
                    self.players.insert(dimension, players);
                }
                PlayerReport::Left(dimension, session) => {
                    if let Some(players) = self.players.get_mut(&dimension) {
                        players.retain(|player| player.session != session);
                    }
                }
            }
        }
    }

    pub fn submit_to(&mut self, dim: Entity, message: ToDim) {
        submit_to(&mut self.app, dim, message);
    }

    pub fn join(&mut self, uuid: Uuid, name: &str) -> (Entity, Vec<PacketPayload>) {
        self.join_in(self.dim, uuid, name)
    }

    pub fn join_in(&mut self, dim: Entity, uuid: Uuid, name: &str) -> (Entity, Vec<PacketPayload>) {
        let anchor = self.admit(dim, uuid, name);
        let packets = self.ticks(anchor, 3);
        (anchor, packets)
    }

    pub fn admit(&mut self, dim: Entity, uuid: Uuid, name: &str) -> Entity {
        let arrival = Arrival {
            uuid,
            name,
            position: DVec3::new(8.5, 64.0, 8.5),
            view_distance: 2,
        };
        admit(&mut self.app, dim, &arrival)
    }

    pub fn measure(&mut self, anchor: Entity, latency: i32) {
        let world = self.app.world_mut();
        let connection = world.get::<SessionConnection>(anchor).unwrap().entity();
        world.entity_mut(connection).insert(Latency(latency));
    }

    pub fn load(&mut self, anchor: Entity) {
        self.queue(anchor, &ServerboundPlayerLoaded);
    }

    pub fn queue<P: Packet + Encode>(&mut self, anchor: Entity, packet: &P) {
        self.queue_arrived(anchor, packet, Instant::now());
    }

    pub fn queue_arrived<P: Packet + Encode>(
        &mut self,
        anchor: Entity,
        packet: &P,
        arrival: Instant,
    ) {
        let mut data = Vec::new();
        packet.encode(&mut data).unwrap();
        let data = Bytes::from(data);
        let trigger = PacketDispatcher::serverbound()
            .with_play(mcrs_minecraft_engine_edge::GAME_SERVERBOUND)
            .dispatch(ConnectionState::Game, P::ID, &data)
            .unwrap()
            .expect("the packet has a structure");
        let world = self.app.world_mut();
        if let Some(connection) = world
            .get::<SessionConnection>(anchor)
            .map(SessionConnection::entity)
        {
            trigger.raise(world.commands(), connection, data.clone());
            world.flush();
        }
        let dim = world
            .get::<SessionPlacement>(anchor)
            .and_then(|placement| placement.place().dim())
            .unwrap_or(self.dim);
        let session = self.session_of(anchor).expect("the anchor has a session");
        self.app
            .world_mut()
            .resource_mut::<DimInputs>()
            .send_serverbound(
                dim,
                InboundPlayerPacket {
                    session,
                    id: P::ID,
                    trigger,
                    data,
                    arrival,
                },
            );
    }

    pub fn send<P: Packet + Encode>(&mut self, anchor: Entity, packet: &P) -> Vec<PacketPayload> {
        self.queue(anchor, packet);
        self.ticks(anchor, 2)
    }

    pub fn send_to<P: Packet + Encode, R: Send + 'static>(
        &mut self,
        anchor: Entity,
        packet: &P,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> (Vec<PacketPayload>, R) {
        self.queue(anchor, packet);
        self.ticks_to(anchor, 2, job)
    }

    pub fn player(&mut self, anchor: Entity) -> Entity {
        self.player_in(self.dim, anchor)
            .expect("the player is in the dimension")
    }

    pub fn player_in(&mut self, dim: Entity, anchor: Entity) -> Option<Entity> {
        let session = self.session_of(anchor)?;
        player_of(self.world_in(dim), session)
    }

    pub fn seen(&self, anchor: Entity) -> SeenPlayer {
        self.seen_in(self.dim, anchor)
            .expect("the player is in the dimension")
    }

    pub fn seen_in(&self, dim: Entity, anchor: Entity) -> Option<SeenPlayer> {
        let session = self.session_of(anchor)?;
        let key = self
            .app
            .world()
            .get::<ResourceKeyBuf<Dimension>>(dim)
            .expect("the dimension has a key");
        let players = self.players.get(key)?;
        players
            .iter()
            .find(|player| player.session == session)
            .copied()
    }

    pub fn session_of(&self, anchor: Entity) -> Option<PlayerSession> {
        session_of(&self.app, anchor)
    }
}

pub fn player_of(world: &mut World, session: PlayerSession) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &Owner), With<Player>>()
        .iter(world)
        .find(|(_, owner)| owner.0 == session)
        .map(|(player, _)| player)
}

pub fn tick(app: &mut App) -> Vec<OutboundPlayerPacket> {
    app.update();
    mcrs_minecraft_engine_server::runner::between_ticks(app);
    let world = app.world_mut();
    deliver_answers(world, Answers::All);
    let mut messages = world.resource_mut::<Messages<OutboundPlayerPacket>>();
    let sent: Vec<OutboundPlayerPacket> = messages.drain().collect();
    messages.write_batch(sent.iter().cloned());
    let read = with_crowd_bytes(world, sent);
    run_pending_flush(world);
    read
}

pub fn with_crowd_bytes(
    world: &World,
    mut sent: Vec<OutboundPlayerPacket>,
) -> Vec<OutboundPlayerPacket> {
    let pending = world.resource::<PendingConnections>();
    for packet in &mut sent {
        if let PacketPayload::Crowd(crowd) = &packet.data {
            let batch = pending.batches.get(crowd.batch).expect("the batch is held");
            let rows = batch.picks(&crowd.picks).iter();
            let bytes: Vec<u8> = rows
                .flat_map(|&row| batch.table.row(row))
                .copied()
                .collect();
            packet.data = PacketPayload::Replication(vec![bytes.into()]);
        }
    }
    sent
}

pub fn submit_to(app: &mut App, dim: Entity, message: ToDim) {
    let sent = app
        .world_mut()
        .resource_mut::<DimInputs>()
        .send_control(dim, message);
    assert!(sent, "the dimension takes the message");
}

pub fn session_of(app: &App, anchor: Entity) -> Option<PlayerSession> {
    app.world().get::<Session>(anchor).map(|session| session.0)
}

pub struct Arrival<'a> {
    pub uuid: Uuid,
    pub name: &'a str,
    pub position: DVec3,
    pub view_distance: u8,
}

pub fn admit(app: &mut App, dim: Entity, arrival: &Arrival<'_>) -> Entity {
    admit_with_file(app, dim, arrival, &PersistedSnapshot::new())
}

pub fn admit_with_file(
    app: &mut App,
    dim: Entity,
    arrival: &Arrival<'_>,
    file: &PersistedSnapshot,
) -> Entity {
    let mut snapshot = file.clone();
    for (key, tag) in joining_snapshot(arrival) {
        snapshot.insert(key, tag);
    }
    admit_snapshot(app, dim, arrival, snapshot)
}

pub fn prepare_unplaced(app: &mut App, dim: Entity, arrival: &Arrival<'_>) -> Entity {
    let (anchor, session) = open_session(app, arrival, Place::Preparing(dim));
    submit_to(
        app,
        dim,
        ToDim::Prepare(PrepareJoin {
            session,
            pose: JoinPose::Facing(Rotation::new(0.0, 0.0)),
        }),
    );
    anchor
}

pub fn enter_prepared(app: &mut App, dim: Entity, arrival: &Arrival<'_>, anchor: Entity) {
    let snapshot = joining_snapshot(arrival);
    app.world_mut()
        .get_mut::<SessionPlacement>(anchor)
        .expect("the anchor has a placement")
        .set(Place::Joining(dim));
    let session = session_of(app, anchor).expect("the anchor has a session");
    submit_spawn(app, dim, session, snapshot);
}

pub fn start_preparation(app: &mut App, connection: Entity) {
    app.world_mut()
        .entity_mut(connection)
        .insert((ConnectionState::Configuration, ConfigurationStep::Preparing));
}

pub fn acknowledge_configuration(app: &mut App, connection: Entity) {
    let world = app.world_mut();
    world.trigger(Received::<ServerboundFinishConfiguration>::new(
        connection,
        Bytes::new(),
    ));
    world.flush();
}

fn joining_snapshot(arrival: &Arrival<'_>) -> PersistedSnapshot {
    crate::support::joining_snapshot(
        arrival.position,
        Vec2::ZERO,
        Some(crate::support::client_info_with_view_distance(
            arrival.view_distance,
        )),
    )
}

fn admit_snapshot(
    app: &mut App,
    dim: Entity,
    arrival: &Arrival<'_>,
    snapshot: PersistedSnapshot,
) -> Entity {
    let (anchor, session) = open_session(app, arrival, Place::Joining(dim));
    submit_spawn(app, dim, session, snapshot);
    anchor
}

fn open_session(app: &mut App, arrival: &Arrival<'_>, place: Place) -> (Entity, PlayerSession) {
    let session = app
        .world_mut()
        .resource_mut::<PlayerSessionCounter>()
        .next(|_| false);
    let anchor = app
        .world_mut()
        .spawn((
            GameProfile {
                id: arrival.uuid,
                username: arrival.name.into(),
                properties: ProfileProperties::default(),
            },
            SessionBundle::placed(session, placed_at(place)),
        ))
        .id();
    app.world_mut().spawn(HostAnchorRef(anchor));
    (anchor, session)
}

fn submit_spawn(app: &mut App, dim: Entity, session: PlayerSession, snapshot: PersistedSnapshot) {
    let world = app.world();
    let anchor = world
        .resource::<SessionAnchors>()
        .get(session)
        .expect("the session has an anchor");
    let connection = world
        .get::<SessionConnection>(anchor)
        .expect("the session has a connection")
        .entity();
    let profile = world
        .get::<GameProfile>(anchor)
        .expect("the session has a profile")
        .clone();
    submit_to(
        app,
        dim,
        ToDim::Spawn(InboundPlayerSpawn {
            session,
            profile,
            snapshot,
            dimensions: Vec::new().into(),
        }),
    );
    app.world_mut().trigger(Join { entity: connection });
}

pub fn replicated(packets: &[PacketPayload]) -> Vec<(i32, Vec<u8>)> {
    let mut out = Vec::new();
    for packet in packets {
        let PacketPayload::Replication(chunks) = packet else {
            continue;
        };
        for chunk in chunks {
            for packet in record_packets(chunk) {
                let mut packet = packet.expect("a record holds its whole length");
                let id = VarInt::decode(&mut packet)
                    .expect("a record starts with its id")
                    .0;
                out.push((id, packet.to_vec()));
            }
        }
    }
    out
}

pub fn decoded<P: Packet + for<'a> Decode<'a>>(packets: &[PacketPayload]) -> Vec<P> {
    replicated(packets)
        .into_iter()
        .filter(|(id, _)| *id == P::ID)
        .map(|(_, bytes)| P::decode(&mut bytes.as_slice()).unwrap())
        .collect()
}

pub fn own_body<P: Packet>(packet: &PacketPayload) -> Option<&[u8]> {
    let PacketPayload::OwnEntityState(bytes) = packet else {
        return None;
    };
    let mut rest: &[u8] = bytes;
    let id = VarInt::decode(&mut rest).unwrap();
    (id.0 == P::ID).then_some(rest)
}

pub fn own_decoded<'a, P: Packet + Decode<'a>>(
    packets: &'a [PacketPayload],
) -> impl Iterator<Item = P> {
    packets
        .iter()
        .filter_map(own_body::<P>)
        .map(|mut body| P::decode(&mut body).unwrap())
}

pub fn health_updates(packets: &[PacketPayload]) -> Vec<f32> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::SetHealth(health) => Some(health.health),
            _ => None,
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct Kill {
    pub id: i32,
    pub message: Text,
}

pub fn kills(packets: &[PacketPayload]) -> Vec<Kill> {
    packets
        .iter()
        .filter_map(|payload| match payload {
            PacketPayload::PlayerCombatKill { player_id, message } => Some(Kill {
                id: player_id.0,
                message: message.clone(),
            }),
            _ => None,
        })
        .collect()
}

pub fn player_info(packets: &[PacketPayload]) -> Vec<(i32, Vec<u8>)> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerInfo(bytes) => {
                let mut body: &[u8] = bytes;
                let id = VarInt::decode(&mut body)
                    .expect("a packet starts with its id")
                    .0;
                Some((id, body.to_vec()))
            }
            _ => None,
        })
        .collect()
}

pub fn sent_to(session: PlayerSession, packets: Vec<OutboundPlayerPacket>) -> Vec<PacketPayload> {
    packets
        .into_iter()
        .filter(|packet| match &packet.target {
            PacketTarget::SinglePlayer(target) => *target == session,
            PacketTarget::PlayerSet(targets) => targets.contains(&session),
            PacketTarget::AllPlayers => true,
            PacketTarget::AllInDim(_) => false,
        })
        .map(|packet| packet.data)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthView {
    pub health: HealthState,
    pub timers: HurtTimersState,
    pub death_time: Option<u8>,
}

impl HealthView {
    pub fn alive(health: f32) -> Self {
        Self {
            health: HealthState::new(health),
            timers: HurtTimersState::default(),
            death_time: None,
        }
    }
}

pub fn health_view(world: &World, entity: Entity) -> Option<HealthView> {
    Some(HealthView {
        health: *world.get::<Health>(entity)?.state(),
        timers: *world.get::<HurtTimers>(entity)?.state(),
        death_time: world
            .get::<Dying>(entity)
            .map(|dying| dying.state().death_time),
    })
}

pub fn set_health(world: &mut World, entity: Entity, health: f32) {
    world.write_message(HealthRequest::set(entity, health));
}

pub fn travel(world: &mut World, player: Entity, dimension: &str, transform: Transform) {
    let request = EntityTeleportRequest {
        dimension: Some(dimension.parse().unwrap()),
        ..EntityTeleportRequest::to(player, transform)
    };
    request.apply(world).expect("the teleport is accepted");
}

pub fn pending_teleport(world: &World, player: Entity) -> Option<(i32, DVec3)> {
    world
        .get::<TeleportSync>(player)
        .and_then(TeleportSync::pending)
        .map(|pending| (pending.id, pending.destination.translation))
}
