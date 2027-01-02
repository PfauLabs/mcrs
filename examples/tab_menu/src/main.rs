mod tab_menu_plugin;

use bevy_app::AppExit;

use crate::tab_menu_plugin::TabMenuPlugin;

fn main() -> AppExit {
    let Some(port) = mcrs_minecraft_demo_server::port(std::env::args_os().nth(1)) else {
        eprintln!("usage: mcrs_minecraft_tab_menu [port]");
        return AppExit::error();
    };
    mcrs_minecraft_demo_server::run(port, |_| {}, TabMenuPlugin)
}
