#![expect(
    clippy::disallowed_methods,
    reason = "the server binary reads its settings from the environment"
)]

use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_app::{App, AppExit, Last, Plugin, PluginGroup, Update};
use bevy_ecs::error::{BevyError, ErrorContext, FallbackErrorHandler, Severity};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Res, ResMut};
use bevy_log::{Level, LogPlugin, tracing_subscriber};
use mcrs_metrics::Page;
use mcrs_minecraft_client_jar::{ClientJar, Progress};
use mcrs_minecraft_console::{ConsoleAnswers, ConsoleLines, ConsolePlugin, log_console_answers};
use mcrs_minecraft_engine_access::{BANLIST_FILE, BanList, WHITELIST_FILE, Whitelist};
use mcrs_minecraft_engine_cells::DimensionExecutor;
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_login::configuration::ServerBrand;
use mcrs_minecraft_engine_login::login::{JoinLimits, JoinRate, LoginSettings};
use mcrs_minecraft_engine_metrics::{
    CollectMetrics, ConnectionMetricsPlugin, DimensionMetricsPlugin, MetricsExporterPlugin,
    PacketMetricsPlugin, TickMetricsPlugin,
};
use mcrs_minecraft_engine_mob_debug::MobDebugPlugin;
use mcrs_minecraft_engine_server::{
    DimensionWorldsPlugin, ServerCorePlugin, ServerNetworkPlugin, WorldFolder,
};
use mcrs_minecraft_engine_shared::{OPS_FILE, OpList};
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_network_readers::ReadMode;
use mcrs_minecraft_network_server::{BungeeCordTrust, ForwardingSecret, GuardTokens, Upstream};
use mcrs_minecraft_protocol_translation::{Selector, UpdateTags};
use mcrs_minecraft_random::zoom::obfuscate_seed;
use mcrs_minecraft_server::{MinecraftServerPlugins, VanillaMobsPlugins};
use mcrs_minecraft_server_settings::{
    DimensionExecutorSetting, ForwardingProxies, LoginModeSetting, ReadModeSetting, ServerSettings,
    SettingOutcome,
};
use mcrs_minecraft_vanilla_access::{AccessCommandsPlugin, AccessPlugin};
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_move_check::MoveCheckPlugin;
use mcrs_minecraft_vanilla_respawn::{SpawnResidency, VanillaRespawnPlugin};
use mcrs_minecraft_vanilla_worldgen::WorldGenPlugin;

const LOG_FILTER: &str = "mcrs_minecraft_server=debug,mcrs_minecraft_engine=debug,mcrs_minecraft_engine_edge::column_views=trace,mcrs_minecraft_engine_session::chunk_view=trace,mcrs_minecraft_network=debug";

#[cfg(all(target_os = "linux", target_env = "gnu", target_arch = "x86_64"))]
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

fn main() -> AppExit {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("the async runtime does not start: {error}");
            return AppExit::error();
        }
    };
    let _entered = runtime.enter();
    serve()
}

fn respawn(settings: &ServerSettings) -> VanillaRespawnPlugin {
    VanillaRespawnPlugin {
        join_distance: settings
            .world
            .join_distance
            .unwrap_or(VanillaRespawnPlugin::default().join_distance),
        residency: if settings.keep_spawn_loaded {
            SpawnResidency::Resident
        } else {
            SpawnResidency::OnDemand
        },
    }
}

fn serve() -> AppExit {
    let mut app = App::new();
    app.insert_resource(FallbackErrorHandler(log_instead_of_panic));
    app.add_dimension_plugin(LogInsteadOfPanicPlugin);
    app.insert_resource(ServerBrand(env!("MCRS_SERVER_BRAND")));
    app.add_plugins(LogPlugin {
        filter: log_filter(std::env::var("RUST_LOG").ok().as_deref()),
        level: Level::INFO,
        fmt_layer: |_| {
            Some(Box::new(
                tracing_subscriber::fmt::Layer::default()
                    .with_writer(std::io::stderr)
                    .with_ansi(false),
            ))
        },
        ..Default::default()
    });
    #[cfg(feature = "telemetry-diagnostics")]
    app.add_plugins((
        bevy_diagnostic::FrameTimeDiagnosticsPlugin::default(),
        bevy_diagnostic::EntityCountDiagnosticsPlugin::default(),
    ));
    let ops = match OpList::read(Path::new(OPS_FILE)) {
        Ok(ops) => ops,
        Err(error) => {
            bevy_log::error!("{error}");
            return AppExit::error();
        }
    };
    let Some(settings) = ServerSettings::read(
        |name| std::env::var(format!("MCRS_{name}")).ok(),
        |error| match error.outcome {
            SettingOutcome::KeepsDefault => bevy_log::warn!("{error}"),
            SettingOutcome::StopsStart => bevy_log::error!("{error}"),
        },
    ) else {
        return AppExit::error();
    };
    let world = world_folder();
    let network = match network(&settings, world.as_deref()) {
        Ok(network) => network,
        Err(error) => {
            bevy_log::error!("{error}");
            return AppExit::error();
        }
    };
    let mut server = MinecraftServerPlugins {
        core: ServerCorePlugin {
            compute_threads: settings.compute_threads,
            ..MinecraftServerPlugins::default().core
        },
        worlds: DimensionWorldsPlugin {
            world: world.map(WorldFolder::Save),
            ops,
            seed: settings.world.seed,
            preset: settings.world.preset.clone(),
            default_game_mode: settings.default_game_mode,
            start_difficulty: Some(settings.difficulty),
            spawn: settings.world.spawn,
            max_view_distance: settings.max_view_distance,
            dimension_executor: dimension_executor(settings.dimension_executor),
            ..Default::default()
        },
        world_gen: WorldGenPlugin::default(),
        lighting: LightingPlugin,
        respawn: respawn(&settings),
        network,
    }
    .with_local_packs(settings.world.local_packs.iter().cloned())
    .build();
    if !settings.mob_ai {
        server = VanillaMobsPlugins::disable_in(server);
    }
    app.add_plugins((
        server,
        AccessPlugin {
            whitelist: Whitelist::read(Path::new(WHITELIST_FILE)).enabled(settings.white_list),
            banlist: BanList::read(Path::new(BANLIST_FILE)),
        },
        AccessCommandsPlugin,
        ConsolePlugin {
            lines: ConsoleLines::StandardInput,
            answers: ConsoleAnswers::Log(english()),
        },
    ));
    if settings.debug_views {
        app.add_plugins(MobDebugPlugin);
    }
    if settings.move_check {
        app.add_plugins(MoveCheckPlugin);
    }
    export_metrics(&mut app, settings.metrics_address);
    forward_shutdown_signal(&mut app);
    mcrs_minecraft_engine_server::run_server_loop_with(app, log_console_answers)
}

fn export_metrics(app: &mut App, address: Option<SocketAddr>) {
    let Some(address) = address else {
        return;
    };
    app.add_plugins((
        MetricsExporterPlugin { address },
        TickMetricsPlugin,
        ConnectionMetricsPlugin,
        PacketMetricsPlugin,
        DimensionMetricsPlugin,
    ));
    app.add_systems(Last, write_build.in_set(CollectMetrics));
}

fn write_build(mut page: ResMut<Page>) {
    page.gauge(
        "mcrs_build_info",
        "The release of the server and of the game.",
    )
    .sample(
        &[
            ("version", env!("CARGO_PKG_VERSION")),
            ("minecraft", mcrs_minecraft_core::VERSION.name),
        ],
        1,
    );
}

#[derive(Resource)]
struct ShutdownSignal(tokio::sync::mpsc::Receiver<()>);

fn forward_shutdown_signal(app: &mut App) {
    let (signal_send, signal_recv) = tokio::sync::mpsc::channel(1);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = signal_send.send(()).await;
        shutdown_signal().await;
        std::process::exit(1);
    });
    app.insert_resource(ShutdownSignal(signal_recv));
    app.add_systems(Update, request_shutdown.run_if(shutdown_signalled));
}

fn shutdown_signalled(signal: Res<ShutdownSignal>) -> bool {
    !signal.0.is_empty()
}

fn request_shutdown(
    mut signal: ResMut<ShutdownSignal>,
    mut requests: MessageWriter<ShutdownRequest>,
) {
    if signal.0.try_recv().is_ok() {
        requests.write(ShutdownRequest);
    }
}

fn log_instead_of_panic(error: BevyError, context: ErrorContext) {
    match error.severity() {
        Severity::Panic => bevy_ecs::error::error(error, context),
        _ => bevy_ecs::error::match_severity(error, context),
    }
}

#[derive(Clone)]
struct LogInsteadOfPanicPlugin;

impl Plugin for LogInsteadOfPanicPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(FallbackErrorHandler(log_instead_of_panic));
    }
}

fn login_settings(settings: &ServerSettings) -> LoginSettings {
    LoginSettings {
        prevent_proxy_connections: settings.prevent_proxy_connections,
        key_rotation_period: Duration::from_secs(u64::from(settings.key_rotation_period_seconds)),
        ..LoginSettings::default()
    }
}

fn join_limits(settings: &ServerSettings) -> JoinLimits {
    let defaults = JoinLimits::default();
    JoinLimits {
        max_players: settings.max_players.unwrap_or(defaults.max_players),
        per_ip: settings
            .max_players_per_ip
            .map_or(defaults.per_ip, |setting| {
                setting.limit().map(NonZeroU32::get)
            }),
        join_rate: settings.join_rate.map_or(defaults.join_rate, |setting| {
            setting.limit().map(|rate| JoinRate {
                capacity: rate.at_once.get(),
                period: Duration::from_secs(u64::from(rate.seconds_for_one.get())),
            })
        }),
    }
}

fn login_mode(setting: &LoginModeSetting) -> Result<LoginMode, String> {
    Ok(match setting {
        LoginModeSetting::Online => LoginMode::Online,
        LoginModeSetting::Offline => LoginMode::Offline,
        LoginModeSetting::Velocity(secret) => LoginMode::Velocity(
            ForwardingSecret::new(&secret.0)
                .map_err(|error| format!("MCRS_FORWARDING_SECRET: {error}"))?,
        ),
        LoginModeSetting::BungeeCord(tokens) => LoginMode::BungeeCord(BungeeCordTrust::Tokens(
            GuardTokens::new(tokens.iter().map(|token| &token.0))
                .map_err(|error| format!("MCRS_FORWARDING_TOKENS: {error}"))?,
        )),
        LoginModeSetting::BungeeCordUnverified => {
            LoginMode::BungeeCord(BungeeCordTrust::Unverified)
        }
    })
}

fn upstreams(settings: &ServerSettings) -> Vec<Upstream> {
    let mut upstreams: Vec<Upstream> = settings
        .proxy_upstreams
        .iter()
        .map(|address| Upstream::new(*address).with_proxy_header())
        .collect();
    match &settings.forwarding_proxies {
        ForwardingProxies::Listed(proxies) => {
            upstreams.extend(proxies.iter().copied().map(Upstream::new));
        }
        ForwardingProxies::Any => upstreams.push(Upstream::any()),
    }
    upstreams
}

fn network(settings: &ServerSettings, world: Option<&Path>) -> Result<ServerNetworkPlugin, String> {
    let defaults = ServerNetworkPlugin::default();
    let mut bind_address = defaults.bind_address;
    if let Some(ip) = settings.bind_address {
        bind_address.set_ip(ip);
    }
    if let Some(port) = settings.port {
        bind_address.set_port(port);
    }
    Ok(ServerNetworkPlugin {
        bind_address,
        announce_on_lan: settings.lan_announce,
        compression_threshold: settings
            .compression_threshold
            .map_or(defaults.compression_threshold, Into::into),
        accepts_transfers: settings.accept_transfers,
        hide_online_players: settings.hide_online_players,
        join_limits: join_limits(settings),
        enable_status: settings.enable_status,
        login_mode: login_mode(&settings.login_mode)?,
        login: login_settings(settings),
        upstreams: upstreams(settings),
        selector: selector(settings, world),
        update_tags: update_tags(settings),
        read_mode: read_mode(settings.network_read_mode),
        ..defaults
    })
}

fn dimension_executor(setting: DimensionExecutorSetting) -> DimensionExecutor {
    match setting {
        DimensionExecutorSetting::Single => DimensionExecutor::Single,
        DimensionExecutorSetting::Multi => DimensionExecutor::Multi,
    }
}

fn read_mode(setting: ReadModeSetting) -> ReadMode {
    match setting {
        ReadModeSetting::Auto => ReadMode::Auto,
        ReadModeSetting::IoUring => ReadMode::IoUring,
        ReadModeSetting::Epoll => ReadMode::Epoll,
        ReadModeSetting::Tokio => ReadMode::Tokio,
    }
}

fn update_tags(settings: &ServerSettings) -> UpdateTags {
    settings
        .short_update_tags
        .clone()
        .map_or(UpdateTags::Full, |keep| UpdateTags::Short { keep })
}

fn selector(settings: &ServerSettings, world: Option<&Path>) -> Selector {
    let selector = Selector::default();
    if world.is_some_and(|folder| folder.join("level.dat").is_file()) {
        selector
    } else {
        selector.with_hashed_seed(obfuscate_seed(settings.world.seed as i64))
    }
}

fn english() -> Language {
    mcrs_minecraft_client_jar::english(&ClientJar::Installed, &Progress::default()).unwrap_or_else(
        |error| {
            bevy_log::warn!(%error, "the console writes translation keys, not English");
            Language::default()
        },
    )
}

fn log_filter(rust_log: Option<&str>) -> String {
    rust_log
        .map(str::trim)
        .filter(|filter| !filter.is_empty())
        .unwrap_or(LOG_FILTER)
        .to_owned()
}

fn world_folder() -> Option<PathBuf> {
    let path = std::env::args_os().nth(1).map(PathBuf::from)?;
    if !path.is_dir() {
        eprintln!("not a world folder: {}", path.display());
        std::process::exit(1);
    }
    Some(path)
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
                return;
            }
            Err(error) => bevy_log::error!("SIGTERM is not handled: {error}"),
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_close, ctrl_shutdown};
        match (ctrl_break(), ctrl_close(), ctrl_shutdown()) {
            (Ok(mut ctrl_break), Ok(mut close), Ok(mut system_shutdown)) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = ctrl_break.recv() => {}
                    _ = close.recv() => {}
                    _ = system_shutdown.recv() => {}
                }
                return;
            }
            (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
                bevy_log::error!("the console events are not handled: {error}");
            }
        }
    }
    if let Err(error) = tokio::signal::ctrl_c().await {
        bevy_log::error!("Ctrl+C is not handled: {error}");
        std::future::pending::<()>().await;
    }
}
