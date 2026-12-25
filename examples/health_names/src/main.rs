mod health_names_plugin;

use bevy_app::{App, AppExit};
use bevy_log::LogPlugin;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_server::run_server_loop;
use mcrs_minecraft_server::MinecraftServerPlugins;

use crate::health_names_plugin::HealthNamesPlugin;

fn main() -> AppExit {
    let Ok(port) = std::env::args()
        .nth(1)
        .map_or(Ok(25565), |port| port.parse::<u16>())
    else {
        eprintln!("usage: mcrs_minecraft_health_names [port]");
        return AppExit::error();
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("the async runtime does not start: {error}");
            return AppExit::error();
        }
    };
    let _entered = runtime.enter();

    let mut server = MinecraftServerPlugins::default();
    server.network.bind_address.set_port(port);
    server.network.login_mode = LoginMode::Offline;
    "flat".clone_into(&mut server.worlds.preset);
    // A local demo: the reader of the README runs `/summon`.
    server.worlds.default_op_level = 4;

    let mut app = App::new();
    app.add_plugins((LogPlugin::default(), server, HealthNamesPlugin));
    run_server_loop(app)
}
