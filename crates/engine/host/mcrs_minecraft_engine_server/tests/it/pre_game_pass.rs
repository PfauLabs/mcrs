use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bevy_app::App;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::{PreGamePass, TickWake, Woken, run_pre_game_pass};
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_dimensions::{FirstStart, StartList};
use mcrs_minecraft_engine_login::login::JoinLimits;
use mcrs_minecraft_engine_server::runner::between_ticks;
use mcrs_minecraft_engine_server::{BoundAddress, DimensionWorldsPlugin};
use mcrs_minecraft_network::join::{Join, OnlineLogin, log_in};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::configuration::ClientboundSelectKnownPacks;
use mcrs_minecraft_protocol::uuid::Uuid;
use tokio::net::TcpStream;
use tokio::runtime::Runtime;

use crate::connection_limits::{SERVER_FULL, limits};
use crate::server::{add_server, server_app};

const TIMEOUT: Duration = Duration::from_secs(60);

fn playing_server(max_players: u32) -> App {
    let network = limits(JoinLimits {
        max_players,
        ..JoinLimits::default()
    });
    let app = server_app(DimensionWorldsPlugin::default(), network);
    playing(app)
}

fn playing(mut app: App) -> App {
    app.finish();
    app.cleanup();
    let deadline = Instant::now() + TIMEOUT;
    while *app.world().resource::<State<AppState>>().get() != AppState::Playing {
        assert!(Instant::now() < deadline, "the server never played");
        app.update();
    }
    while !start_list_is_open(&app) || app.world().contains_resource::<FirstStart>() {
        assert!(Instant::now() < deadline, "the first start never ended");
        app.update();
        between_ticks(&mut app);
    }
    app.update();
    app
}

fn start_list_is_open(app: &App) -> bool {
    let running = app.world().resource::<RunningDimensions>();
    let mut listed = app.world().resource::<StartList>().iter();
    listed.all(|row| running.find(&row.key).is_some())
}

fn without_a_tick<T: Send + 'static>(
    app: &mut App,
    client: impl Future<Output = T> + Send + 'static,
) -> T {
    let runtime = Runtime::new().unwrap();
    let client = runtime.spawn(client);
    let deadline = Instant::now() + TIMEOUT;
    while !client.is_finished() {
        assert!(Instant::now() < deadline, "the login waits for a tick");
        let wake = app.world().resource::<TickWake>();
        let woken = wake.wait(Instant::now() + Duration::from_millis(50));
        if woken == Some(Woken::PreGame) {
            run_pre_game_pass(app.world_mut());
        }
    }
    runtime.block_on(client).unwrap()
}

async fn logged_in(address: SocketAddr, name: &str) -> Result<PacketIo<TcpStream>, String> {
    let mut io = PacketIo::connect(address).await.unwrap();
    let request = Join {
        server_address: address.ip().to_string(),
        server_port: address.port(),
        remote_addr: address,
        username: name.to_owned(),
        profile_id: Uuid::nil(),
        protocol_version: VERSION.protocol_version,
        view_distance: 2,
        holds_vanilla_pack: false,
        online: OnlineLogin::default(),
    };
    log_in(&mut io, &request)
        .await
        .map(|_| io)
        .map_err(|error| format!("{error:#}"))
}

#[test]
fn login_seq_007_a_login_reaches_the_configuration_without_a_tick() {
    let mut app = playing_server(20);
    let address = app.world().resource::<BoundAddress>().0;
    without_a_tick(&mut app, async move {
        let mut io = logged_in(address, "a").await.unwrap();
        while io.recv_frame().await.unwrap().0 != ClientboundSelectKnownPacks::ID {}
    });
}

#[test]
fn login_seq_007_two_logins_between_ticks_do_not_take_the_same_last_place() {
    let mut app = playing_server(1);
    let address = app.world().resource::<BoundAddress>().0;
    let (a, b) = without_a_tick(&mut app, async move {
        tokio::join!(logged_in(address, "a"), logged_in(address, "b"))
    });
    let refusal = match (a, b) {
        (Ok(_), Err(refusal)) | (Err(refusal), Ok(_)) => refusal,
        (Ok(_), Ok(_)) => panic!("both players took the last place"),
        (Err(a), Err(b)) => panic!("nobody took the last place: {a}, {b}"),
    };
    assert!(refusal.contains(SERVER_FULL), "{refusal}");
}

#[derive(Resource, Default)]
struct UserPasses(u32);

fn count_user_passes(mut passes: ResMut<UserPasses>) {
    passes.0 += 1;
}

#[test]
fn login_seq_007_a_system_in_the_pass_before_the_plugins_does_not_stop_the_login() {
    let mut app = App::new();
    app.init_resource::<UserPasses>();
    app.add_systems(PreGamePass, count_user_passes);
    add_server(
        &mut app,
        DimensionWorldsPlugin::default(),
        limits(JoinLimits::default()),
    );
    let mut app = playing(app);
    let address = app.world().resource::<BoundAddress>().0;
    without_a_tick(&mut app, async move {
        let mut io = logged_in(address, "a").await.unwrap();
        while io.recv_frame().await.unwrap().0 != ClientboundSelectKnownPacks::ID {}
    });
    assert!(app.world().resource::<UserPasses>().0 > 0);
}
