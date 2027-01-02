mod homes_plugin;

use std::path::PathBuf;

use bevy_app::AppExit;

use crate::homes_plugin::{HomesPlugin, parse_places};

const WARPS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/warps.txt");
// Relative to the working directory, so that a run does not write into the sources.
const HOMES: &str = "target/homes";

fn main() -> AppExit {
    let Some(port) = mcrs_minecraft_demo_server::port(std::env::args_os().nth(1)) else {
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
    mcrs_minecraft_demo_server::run(
        port,
        |server| {
            // A local demo: the reader of the README runs `/arena create`.
            server.worlds.default_op_level = 4;
        },
        HomesPlugin {
            homes: PathBuf::from(HOMES),
            warps,
        },
    )
}
