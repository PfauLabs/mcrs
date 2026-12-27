use crate::status_publisher::{insert_status, refresh_status, status_due};
use crate::{BridgeTelemetry, InboundRateLimit, LoginMode, ServerSideConnection, run_event_loop};
use crate::{NetworkSet, PreGamePass, TickWake, add_pre_game_pass};
use bevy_app::{App, AppExit, Plugin, PostStartup, Update};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Res;
use bevy_ecs::world::{Mut, World};
use bevy_tasks::AsyncComputeTaskPool;
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network::{FramingJob, KeepAliveSource};
use mcrs_minecraft_network_readers::ReadMode;
use mcrs_minecraft_network_server::{
    AcceptOutcomes, AcceptedConnection, DisconnectTexts, ListenError, ListenSettings, Upstream,
    default_favicon, listen,
};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol_translation::{Selector, Transform};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::num::NonZeroUsize;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::mpsc::Receiver;
use tokio::sync::watch;

pub struct NetworkPlugin {
    pub address: SocketAddr,
    pub announce_on_lan: bool,
    pub max_players: u32,
    pub motd: String,
    pub favicon: Option<String>,
    pub accepts_transfers: bool,
    pub hide_online_players: bool,
    pub enable_status: bool,
    pub rate_limit: InboundRateLimit,
    pub nbt_budget: NbtBudget,
    pub login_mode: LoginMode,
    pub upstreams: Vec<Upstream>,
    pub disconnect: DisconnectTexts,
    pub selector: Selector,
    pub worker_threads: Option<NonZeroUsize>,
    pub read_mode: ReadMode,
}

impl Default for NetworkPlugin {
    fn default() -> Self {
        Self {
            address: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565).into(),
            announce_on_lan: true,
            max_players: 20,
            motd: "mcrs Server".to_owned(),
            favicon: Some(default_favicon()),
            accepts_transfers: false,
            hide_online_players: false,
            enable_status: true,
            rate_limit: InboundRateLimit::default(),
            nbt_budget: NbtBudget::default(),
            login_mode: LoginMode::default(),
            upstreams: Vec::new(),
            disconnect: DisconnectTexts::default(),
            selector: Selector::default(),
            worker_threads: None,
            read_mode: ReadMode::default(),
        }
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct BoundAddress(pub SocketAddr);

#[derive(Resource)]
pub struct Accepting(watch::Receiver<AcceptOutcomes>);

impl Accepting {
    #[must_use]
    pub fn outcomes(&self) -> AcceptOutcomes {
        *self.0.borrow()
    }
}

#[derive(Resource)]
pub struct NetworkRuntime(Runtime);

impl NetworkRuntime {
    #[must_use]
    pub fn handle(&self) -> &Handle {
        self.0.handle()
    }
}

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = build_plugin(app, self) {
            tracing::error!("the network did not start: {error}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn build_plugin(app: &mut App, plugin: &NetworkPlugin) -> Result<(), ListenError> {
    let mut runtime = Builder::new_multi_thread();
    if let Some(threads) = plugin.worker_threads {
        runtime.worker_threads(threads.get());
    }
    let runtime = runtime.enable_all().build()?;
    add_pre_game_pass(app);
    let wake = Some(
        app.world_mut()
            .get_resource_or_init::<TickWake>()
            .pre_game_waker(),
    );
    let (framing_jobs, jobs) = flume::unbounded();
    let listening = listen(
        ListenSettings {
            address: plugin.address,
            announce_on_lan: plugin.announce_on_lan,
            max_players: plugin.max_players,
            motd: plugin.motd.clone(),
            favicon: plugin.favicon.clone(),
            accepts_transfers: plugin.accepts_transfers,
            hide_online_players: plugin.hide_online_players,
            enable_status: plugin.enable_status,
            bungeecord: plugin.login_mode.bungeecord().cloned(),
            upstreams: plugin.upstreams.clone(),
            disconnect: plugin.disconnect.clone(),
            keep_alive: KeepAliveSource::Connection,
            selector: plugin.selector.clone(),
            wake,
            framing_jobs: Some(framing_jobs),
            read_mode: plugin.read_mode,
        },
        runtime.handle(),
    )?;

    app.insert_resource(NetworkRuntime(runtime));
    app.insert_resource(BoundAddress(listening.address));
    app.insert_resource(Accepting(listening.outcomes));
    app.insert_resource(plugin.rate_limit);
    app.insert_resource(plugin.login_mode.clone());
    insert_status(app, listening.status);
    app.add_systems(
        Update,
        refresh_status
            .run_if(status_due)
            .in_set(NetworkSet::RefreshStatus),
    );
    if let Some(webtransport) = listening.webtransport {
        app.insert_resource(webtransport);
    }

    let mut pending = Some((listening.accept, jobs));
    let start_accept_loop = move || {
        if let Some((accept, jobs)) = pending.take() {
            start_framers(&jobs);
            accept.start();
        }
    };
    app.add_systems(PostStartup, start_accept_loop);
    add_connection_spawner(app, listening.connections);
    app.world_mut()
        .get_resource_or_insert_with(PacketDispatcher::serverbound)
        .set_nbt_budget(plugin.nbt_budget);
    app.init_resource::<BridgeTelemetry>();
    app.add_systems(PreGamePass, run_event_loop.in_set(NetworkSet::ReadPackets));

    Ok(())
}

fn start_framers(jobs: &flume::Receiver<FramingJob<Transform>>) {
    let Some(pool) = AsyncComputeTaskPool::try_get() else {
        return;
    };
    for _ in 0..pool.thread_num() {
        let jobs = jobs.clone();
        pool.spawn(async move {
            while let Ok(job) = jobs.recv_async().await {
                job.run();
                tokio::task::yield_now().await;
            }
        })
        .detach();
    }
}

#[derive(Resource)]
struct NewConnections(Receiver<AcceptedConnection<Transform>>);

fn add_connection_spawner(
    app: &mut App,
    new_sessions_recv: Receiver<AcceptedConnection<Transform>>,
) {
    app.insert_resource(NewConnections(new_sessions_recv));
    app.add_systems(
        PreGamePass,
        spawn_new_raw_connections
            .run_if(connections_pending)
            .in_set(NetworkSet::SpawnConnections),
    );
}

fn connections_pending(new: Res<NewConnections>) -> bool {
    !new.0.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "spawns the accepted connections at once, so the systems later in `PreGamePass` see them in the same pass"
    )
)]
fn spawn_new_raw_connections(world: &mut World) {
    world.try_resource_scope(|world, mut new: Mut<NewConnections>| {
        for _ in 0..new.0.len() {
            match new.0.try_recv() {
                Ok(AcceptedConnection { raw, identity }) => {
                    let mut connection =
                        world.spawn((ServerSideConnection { raw }, ConnectionState::Login));
                    if let Some(identity) = identity {
                        connection.insert(identity);
                    }
                }
                Err(_) => break,
            }
        }
    });
}
