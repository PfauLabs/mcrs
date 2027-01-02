mod nap_plugin;
mod pasture_plugin;
mod pets_plugin;
mod scout_plugin;
mod unafraid_mind;

use glam::DVec3;
use mcrs_minecraft_engine_mob_debug::MobDebugPlugin;

use bevy_app::AppExit;

use crate::nap_plugin::NapPlugin;
use crate::pasture_plugin::pasture_plugin;
use crate::pets_plugin::PetsPlugin;
use crate::scout_plugin::scout_plugin;

// The surface of the flat preset. A player joins here and looks to positive z.
const SPAWN: DVec3 = DVec3::new(0.5, -60.0, 0.5);

fn main() -> AppExit {
    let Some(port) = mcrs_minecraft_demo_server::port(std::env::args_os().nth(1)) else {
        eprintln!("usage: mcrs_minecraft_pets [port]");
        return AppExit::error();
    };
    mcrs_minecraft_demo_server::run(
        port,
        |server| {
            server.worlds.spawn = Some(SPAWN.to_array());
            // A local demo: the reader of the README runs `/damage`.
            server.worlds.default_op_level = 4;
        },
        (
            // An operator sees the path and the goals of each pet in the debug screens of the client.
            MobDebugPlugin,
            PetsPlugin { origin: SPAWN },
            pasture_plugin,
            NapPlugin,
            scout_plugin,
        ),
    )
}
