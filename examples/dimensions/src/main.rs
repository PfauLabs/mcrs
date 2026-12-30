mod dimensions_plugin;
mod sky_island;
mod void_world;

use bevy_app::{App, AppExit};
use bevy_log::LogPlugin;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_server::{WorldFolder, run_server_loop};
use mcrs_minecraft_server::MinecraftServerPlugins;

use crate::dimensions_plugin::DimensionsPlugin;

fn main() -> AppExit {
    let mut arguments = std::env::args_os().skip(1);
    let port = arguments.next().map_or(Some(25565), |port| {
        port.to_str().and_then(|port| port.parse::<u16>().ok())
    });
    let Some(port) = port else {
        eprintln!("usage: mcrs_minecraft_dimensions [port] [world folder]");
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
    // With no folder nothing is saved, so no dimension can open at the next start.
    server.worlds.world = arguments
        .next()
        .map(|folder| WorldFolder::Save(folder.into()));
    // A local demo: the reader of the README runs `/dimensions`.
    server.worlds.default_op_level = 4;

    let mut app = App::new();
    app.add_plugins((LogPlugin::default(), server, DimensionsPlugin));
    run_server_loop(app)
}
