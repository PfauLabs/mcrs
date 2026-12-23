#![expect(
    clippy::disallowed_methods,
    reason = "the server binary reads its settings from the environment"
)]

use std::net::SocketAddr;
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
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_login::login::{LoginSettings, NetworkCompressionThreshold};
use mcrs_minecraft_engine_metrics::{
    CollectMetrics, ConnectionMetricsPlugin, DimensionMetricsPlugin, MetricsExporterPlugin,
    PacketMetricsPlugin, TickMetricsPlugin,
};
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, ServerCorePlugin, ServerNetworkPlugin};
use mcrs_minecraft_engine_shared::{OPS_FILE, OpList};
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_network_server::{
    BungeeCordTrust, Forwarding, ForwardingSecret, GuardTokens, Upstream,
};
use mcrs_minecraft_protocol_translation::Selector;
use mcrs_minecraft_random::zoom::obfuscate_seed;
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_server_settings::{ForwardingMode, ServerSettings};
use mcrs_minecraft_vanilla_access::{AccessCommandsPlugin, AccessPlugin};
use mcrs_minecraft_vanilla_light::LightingPlugin;
use mcrs_minecraft_vanilla_mob_ai::VanillaMobAiPlugin;
use mcrs_minecraft_vanilla_respawn::{SpawnResidency, VanillaRespawnPlugin};
use mcrs_minecraft_vanilla_worldgen::WorldGenPlugin;

const LOG_FILTER: &str = "mcrs_minecraft_server=debug,mcrs_minecraft_engine=debug,mcrs_minecraft_engine_edge::column_views=trace,mcrs_minecraft_engine_session::chunk_view=trace,mcrs_minecraft_network=debug";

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
    let mut unreadable_proxy_setting = None;
    let settings = ServerSettings::read(
        |name| std::env::var(format!("MCRS_{name}")).ok(),
        |error| {
            if matches!(error.name, "FORWARDING" | "PROXY_UPSTREAMS") {
                unreadable_proxy_setting.get_or_insert(error);
            } else {
                bevy_log::warn!("{error}");
            }
        },
    );
    if let Some(error) = unreadable_proxy_setting {
        bevy_log::error!(
            "MCRS_{}={:?} is not {}; the server does not start",
            error.name,
            error.value,
            error.expected
        );
        return AppExit::error();
    }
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
            world,
            ops,
            seed: settings.world_seed,
            preset: settings.world_preset.clone(),
            default_game_mode: settings.default_game_mode,
            start_difficulty: Some(settings.difficulty),
            spawn: settings.spawn,
            ..Default::default()
        },
        world_gen: WorldGenPlugin::default(),
        lighting: LightingPlugin::default(),
        respawn: respawn(&settings),
        network,
    }
    .with_local_packs(settings.local_packs.iter().cloned())
    .build();
    if !settings.mob_ai {
        server = server.disable::<VanillaMobAiPlugin>();
    }
    app.add_plugins((
        server,
        AccessPlugin {
            whitelist: Whitelist::read(Path::new(WHITELIST_FILE)),
            banlist: BanList::read(Path::new(BANLIST_FILE)),
        },
        AccessCommandsPlugin,
        ConsolePlugin {
            lines: ConsoleLines::StandardInput,
            answers: ConsoleAnswers::Log(english()),
        },
    ));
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
        online_mode: settings.online_mode,
        prevent_proxy_connections: settings.prevent_proxy_connections,
        key_rotation_period: Duration::from_secs(u64::from(settings.key_rotation_period_seconds)),
        ..LoginSettings::default()
    }
}

fn forwarding(settings: &ServerSettings) -> Result<Option<Forwarding>, String> {
    if settings.forwarding != ForwardingMode::BungeeCord && !settings.forwarding_tokens.is_empty() {
        return Err(
            "MCRS_FORWARDING_TOKENS is set, but the selected mode checks no token; set \
             MCRS_FORWARDING=bungeecord or remove MCRS_FORWARDING_TOKENS"
                .to_owned(),
        );
    }
    Ok(match settings.forwarding {
        ForwardingMode::Off => None,
        ForwardingMode::Velocity => Some(Forwarding::Velocity(
            ForwardingSecret::new(&settings.forwarding_secret.0)
                .map_err(|error| format!("MCRS_FORWARDING_SECRET: {error}"))?,
        )),
        ForwardingMode::BungeeCord => Some(Forwarding::BungeeCord(BungeeCordTrust::Tokens(
            GuardTokens::new(settings.forwarding_tokens.iter().map(|token| &token.0))
                .map_err(|error| format!("MCRS_FORWARDING_TOKENS: {error}"))?,
        ))),
        ForwardingMode::BungeeCordUnverified => {
            Some(Forwarding::BungeeCord(BungeeCordTrust::Unverified))
        }
    })
}

fn network(settings: &ServerSettings, world: Option<&Path>) -> Result<ServerNetworkPlugin, String> {
    let defaults = ServerNetworkPlugin::default();
    let mut bind_address = defaults.bind_address;
    if let Some(port) = settings.port {
        bind_address.set_port(port);
    }
    Ok(ServerNetworkPlugin {
        bind_address,
        announce_on_lan: settings.lan_announce,
        compression_threshold: settings.compression_threshold.map_or_else(
            NetworkCompressionThreshold::default,
            NetworkCompressionThreshold,
        ),
        accepts_transfers: settings.accept_transfers,
        hide_online_players: settings.hide_online_players,
        enable_status: settings.enable_status,
        login: login_settings(settings),
        forwarding: forwarding(settings)?,
        upstreams: settings
            .proxy_upstreams
            .iter()
            .map(|address| Upstream::new(*address).with_proxy_header())
            .collect(),
        selector: selector(settings, world),
        ..defaults
    })
}

fn selector(settings: &ServerSettings, world: Option<&Path>) -> Selector {
    let selector = Selector::default();
    if world.is_some_and(|folder| folder.join("level.dat").is_file()) {
        selector
    } else {
        selector.with_hashed_seed(obfuscate_seed(settings.world_seed as i64))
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
    if let Err(error) = tokio::signal::ctrl_c().await {
        bevy_log::error!("Ctrl+C is not handled: {error}");
        std::future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_network_server::{EmptyForwardingSecret, GuardTokensError};

    use super::*;

    #[test]
    fn fwd_cfg_001_003_each_mode_takes_its_own_secret_or_tokens() {
        let velocity = Ok("Some(Velocity(ForwardingSecret(..)))".to_owned());
        let bungeecord = Ok("Some(BungeeCord(Tokens(GuardTokens(2))))".to_owned());
        let unverified = Ok("Some(BungeeCord(Unverified))".to_owned());
        let no_secret = Err(format!("MCRS_FORWARDING_SECRET: {EmptyForwardingSecret}"));
        let tokens_error =
            |error: GuardTokensError| Err(format!("MCRS_FORWARDING_TOKENS: {error}"));
        let unchecked = Err(
            "MCRS_FORWARDING_TOKENS is set, but the selected mode checks no token; set \
             MCRS_FORWARDING=bungeecord or remove MCRS_FORWARDING_TOKENS"
                .to_owned(),
        );
        let cases = [
            ("off", "", "", Ok("None".to_owned())),
            ("velocity", "a-secret", "", velocity),
            ("velocity", "", "", no_secret),
            ("bungeecord", "", "a-token,b-token", bungeecord),
            (
                "bungeecord",
                "",
                "",
                tokens_error(GuardTokensError::NoToken),
            ),
            (
                "bungeecord",
                "",
                "a-token,",
                tokens_error(GuardTokensError::EmptyToken),
            ),
            ("bungeecord-unverified", "", "", unverified),
            ("off", "", "a-token", unchecked.clone()),
            ("velocity", "a-secret", "a-token", unchecked.clone()),
            ("bungeecord-unverified", "", "a-token", unchecked),
        ];
        let read = |mode: &str, secret: &str, tokens: &str| {
            ServerSettings::read(
                |name| match name {
                    "FORWARDING" => Some(mode.to_owned()),
                    "FORWARDING_SECRET" => Some(secret.to_owned()),
                    "FORWARDING_TOKENS" => Some(tokens.to_owned()),
                    _ => None,
                },
                |error| panic!("{error}"),
            )
        };
        for (mode, secret, tokens, expected) in cases {
            assert_eq!(
                forwarding(&read(mode, secret, tokens)).map(|forwarding| format!("{forwarding:?}")),
                expected,
                "{mode} {secret:?} {tokens:?}"
            );
        }
    }
}
