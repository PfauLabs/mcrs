mod hologram_plugin;

use glam::DVec3;

use bevy_app::AppExit;

use crate::hologram_plugin::HologramPlugin;

// The surface of the flat preset. A player joins here and looks to positive z.
const SPAWN: DVec3 = DVec3::new(0.5, -60.0, 0.5);

fn main() -> AppExit {
    let Some(port) = mcrs_minecraft_demo_server::port(std::env::args_os().nth(1)) else {
        eprintln!("usage: mcrs_minecraft_hologram [port]");
        return AppExit::error();
    };
    mcrs_minecraft_demo_server::run(
        port,
        |server| {
            server.worlds.spawn = Some(SPAWN.to_array());
            // A local demo: the reader of the README runs `/kill`.
            server.worlds.default_op_level = 4;
        },
        HologramPlugin { origin: SPAWN },
    )
}
