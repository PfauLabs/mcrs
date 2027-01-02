mod dimensions_plugin;
mod sky_island;
mod void_world;

use bevy_app::AppExit;
use mcrs_minecraft_engine_server::WorldFolder;

use crate::dimensions_plugin::DimensionsPlugin;

fn main() -> AppExit {
    let mut arguments = std::env::args_os().skip(1);
    let Some(port) = mcrs_minecraft_demo_server::port(arguments.next()) else {
        eprintln!("usage: mcrs_minecraft_dimensions [port] [world folder]");
        return AppExit::error();
    };
    mcrs_minecraft_demo_server::run(
        port,
        |server| {
            // With no folder nothing is saved, so no dimension can open at the next start.
            server.worlds.world = arguments
                .next()
                .map(|folder| WorldFolder::Save(folder.into()));
            // A local demo: the reader of the README runs `/dimensions`.
            server.worlds.default_op_level = 4;
        },
        DimensionsPlugin,
    )
}
