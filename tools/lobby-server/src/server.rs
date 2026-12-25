use std::cell::Cell;
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::num::NonZeroUsize;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, PoisonError};
use std::time::Instant;

use anyhow::Context;
use bevy_app::{App, Plugin, PluginGroup};
use mcrs_metrics::Label;
use mcrs_minecraft_engine_cells::DimensionStats;
use mcrs_minecraft_engine_column_lifecycle::SimulationDistance;
use mcrs_minecraft_engine_connection::PacketKind;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_login::login::{JoinLimits, NetworkCompressionThreshold};
use mcrs_minecraft_engine_server::{BoundAddress, ServerNetworkPlugin, WorldFolder, runner};
use mcrs_minecraft_engine_tick::LoopStats;
use mcrs_minecraft_engine_world::run_server_loop;
use mcrs_minecraft_network_server::Upstream;
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_chat::JoinAnnouncerPlugin;
use mcrs_minecraft_vanilla_mob_ai::VanillaMobAiPlugin;
use mcrs_minecraft_vanilla_respawn::SpawnResidency;

use crate::logging::{self, Spans};
use crate::recorder::{Latest, Recorder};
use crate::sight::CrowdSight;
use crate::views::ViewQueue;
use mcrs_minecraft_lobby_scenario::Clock;
use mcrs_minecraft_lobby_scenario::ServerSetup;
use mcrs_minecraft_lobby_scenario::{Hello, Reply, Request};
use mcrs_minecraft_lobby_scenario::{ServerSeries, TickRecord};
use mcrs_minecraft_lobby_scenario::{SharedResources, own_usage, sample_in_background};

pub const CONTROL_PREFIX: &str = "lobby-bench control ";

#[derive(Debug)]
pub struct ServerArgs {
    pub setup: ServerSetup,
    pub bind: SocketAddr,
    pub control: SocketAddr,
    pub proxies: Vec<IpAddr>,
}

pub fn serve(args: &ServerArgs) -> anyhow::Result<()> {
    let clock = Clock::start();
    let spans = logging::start(&args.setup.log, clock)?;
    let app = build(args);
    let game = app
        .world()
        .get_resource::<BoundAddress>()
        .context("the server did not bind its address")?
        .0;
    let listener = TcpListener::bind(args.control)?;
    let resources = sample_in_background(clock)?;
    let latest = Latest::default();
    let shared = Arc::clone(&latest);
    let (orders, taken) = mpsc::channel();
    let loop_thread = mcrs_minecraft_engine_server::spawn_server_thread(app, move |mut app| {
        let recorder = Recorder::new(app.world_mut(), clock, shared, taken);
        run(app, recorder);
    })?;
    println!("{CONTROL_PREFIX}{}", listener.local_addr()?);
    let desk = ControlDesk {
        clock,
        hello: Hello {
            game,
            pid: std::process::id(),
            instrumented: cfg!(feature = "spans"),
            counts_allocations: cfg!(feature = "count-allocations"),
            debug_build: cfg!(debug_assertions),
            packet_kinds: PacketKind::ALL.map(|kind| kind.name().to_owned()).to_vec(),
            setup: Some(args.setup.clone()),
        },
        latest,
        resources,
        orders,
        spans,
    };
    for stream in listener.incoming() {
        if let Err(error) = desk.answer(stream?) {
            tracing::warn!("the control connection ended: {error:#}");
        }
        anyhow::ensure!(!loop_thread.is_finished(), "the server loop ended");
    }
    Ok(())
}

fn build(args: &ServerArgs) -> App {
    let setup = &args.setup;
    let mut plugins = MinecraftServerPlugins::default();
    plugins.core.asset_path = mcrs_minecraft_fixtures::workspace_root()
        .map(|root| root.join("assets").display().to_string());
    plugins.core.compute_threads = setup.compute_threads.and_then(NonZeroUsize::new);
    plugins.worlds.world = setup.world.clone().map(WorldFolder::Save);
    plugins.worlds.preset.clone_from(&setup.preset);
    plugins.worlds.seed = setup.world_seed;
    if let Some(shown) = setup.shown_limit {
        let limits = plugins.worlds.crowd_limits.get_or_insert_default();
        limits.shown = shown.get();
    }
    plugins.worlds.level_entropy = Some(setup.world_seed);
    plugins.respawn.residency = SpawnResidency::Resident;
    plugins.network = ServerNetworkPlugin {
        bind_address: args.bind,
        announce_on_lan: false,
        compression_threshold: NetworkCompressionThreshold(setup.compression_threshold),
        upstreams: args.proxies.iter().copied().map(Upstream::new).collect(),
        ..ServerNetworkPlugin::embedded()
    };
    plugins.network.join_limits = JoinLimits {
        max_players: u32::MAX,
        per_ip: None,
        join_rate: None,
    };
    let mut group = plugins.build();
    if !setup.join_messages {
        group = group.disable::<JoinAnnouncerPlugin>();
    }
    if !setup.mob_ai {
        group = group.disable::<VanillaMobAiPlugin>();
    }
    let mut app = App::new();
    app.add_plugins(group);
    app.init_resource::<LoopStats>();
    app.init_resource::<DimensionStats>();
    if let Some(horizontal) = setup.simulation_distance {
        app.add_dimension_plugin(Simulation(SimulationDistance {
            horizontal,
            vertical: u8::MAX,
        }));
    }
    app.add_dimension_plugin(CrowdSight::new(setup));
    if let Some(per_second) = setup.full_views_per_second {
        app.add_dimension_plugin(ViewQueue { per_second });
    }
    app
}

fn run(app: App, mut recorder: Recorder) {
    let updated = Cell::new(Instant::now());
    run_server_loop(
        app,
        runner::DEFAULT_TPS,
        |app| {
            updated.set(Instant::now());
            runner::between_ticks(app);
        },
        |app, deadline| {
            recorder.delivered(app.world_mut(), updated.get(), deadline);
            runner::drain_until(app, deadline);
            recorder.drained(app.world());
        },
    );
}

#[derive(Clone)]
struct Simulation(SimulationDistance);

impl Plugin for Simulation {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.0);
    }
}

struct ControlDesk {
    clock: Clock,
    hello: Hello,
    latest: Latest,
    resources: SharedResources,
    orders: Sender<Sender<Vec<TickRecord>>>,
    spans: Spans,
}

impl ControlDesk {
    fn answer(&self, stream: TcpStream) -> anyhow::Result<()> {
        stream.set_nodelay(true)?;
        let mut writer = stream.try_clone()?;
        for line in BufReader::new(stream).lines() {
            let request = serde_json::from_str(&line?)?;
            let quits = matches!(request, Request::Quit);
            let mut reply = serde_json::to_string(&self.reply(&request)?)?;
            reply.push('\n');
            writer.write_all(reply.as_bytes())?;
            if quits {
                std::process::exit(0);
            }
        }
        Ok(())
    }

    fn reply(&self, request: &Request) -> anyhow::Result<Reply> {
        Ok(match request {
            Request::Hello => Reply::Hello(self.hello.clone()),
            Request::Clock => Reply::Clock {
                now_us: self.clock.now(),
            },
            Request::Load => Reply::Load {
                cpu_us: own_usage(self.clock).map_or(0, |usage| usage.cpu_us),
                edge: *self.latest.lock().unwrap_or_else(PoisonError::into_inner),
            },
            Request::Collect => Reply::Series(Box::new(self.collect()?)),
            Request::Quit => Reply::Bye,
        })
    }

    fn collect(&self) -> anyhow::Result<ServerSeries> {
        let (reply, ticks) = mpsc::channel();
        self.orders.send(reply)?;
        let ticks = ticks.recv()?;
        let resources = std::mem::take(
            &mut *self
                .resources
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        Ok(ServerSeries {
            ticks,
            resources: resources.samples,
            threads: resources.threads,
            spans: self.spans.take(),
        })
    }
}
