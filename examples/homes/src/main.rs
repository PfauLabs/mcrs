mod homes_plugin;

use std::path::PathBuf;

use bevy_app::{App, AppExit};
use bevy_log::LogPlugin;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_server::run_server_loop;
use mcrs_minecraft_server::MinecraftServerPlugins;

use crate::homes_plugin::{HomesPlugin, parse_places};

const WARPS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/warps.txt");
// Relative to the working directory, so that a run does not write into the sources.
const HOMES: &str = "target/homes";

fn main() -> AppExit {
    let Ok(port) = std::env::args()
        .nth(1)
        .map_or(Ok(25565), |port| port.parse::<u16>())
    else {
        eprintln!("usage: mcrs_minecraft_homes [port]");
        return AppExit::error();
    };
    let warps = std::fs::read_to_string(WARPS)
        .map_err(|error| error.to_string())
        .and_then(|text| parse_places(&text));
    let warps = match warps {
        Ok(warps) => warps,
        Err(error) => {
            eprintln!("{WARPS}: {error}");
            return AppExit::error();
        }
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
    // A local demo: the reader of the README runs `/arena create`.
    server.worlds.default_op_level = 4;

    let mut app = App::new();
    app.add_plugins((
        LogPlugin::default(),
        server,
        HomesPlugin {
            homes: PathBuf::from(HOMES),
            warps,
        },
    ));
    run_server_loop(app)
}
