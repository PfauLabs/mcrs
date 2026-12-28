mod nap_plugin;
mod pasture_plugin;
mod pets_plugin;
mod scout_plugin;
mod unafraid_mind;

use bevy_app::{App, AppExit};
use bevy_log::LogPlugin;
use glam::DVec3;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_mob_debug::MobDebugPlugin;
use mcrs_minecraft_engine_server::run_server_loop;
use mcrs_minecraft_server::MinecraftServerPlugins;

use crate::nap_plugin::NapPlugin;
use crate::pasture_plugin::pasture_plugin;
use crate::pets_plugin::PetsPlugin;
use crate::scout_plugin::scout_plugin;

// The surface of the flat preset. A player joins here and looks to positive z.
const SPAWN: DVec3 = DVec3::new(0.5, -60.0, 0.5);

fn main() -> AppExit {
    let Ok(port) = std::env::args()
        .nth(1)
        .map_or(Ok(25565), |port| port.parse::<u16>())
    else {
        eprintln!("usage: mcrs_minecraft_pets [port]");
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
    server.worlds.spawn = Some(SPAWN.to_array());
    // A local demo: the reader of the README runs `/damage`.
    server.worlds.default_op_level = 4;

    let mut app = App::new();
    app.add_plugins((
        LogPlugin::default(),
        server,
        // An operator sees the path and the goals of each pet in the debug screens of the client.
        MobDebugPlugin,
        PetsPlugin { origin: SPAWN },
        pasture_plugin,
        NapPlugin,
        scout_plugin,
    ));
    run_server_loop(app)
}
