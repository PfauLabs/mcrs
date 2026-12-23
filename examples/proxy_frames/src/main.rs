use std::net::IpAddr;

use bevy_app::{App, AppExit};
use bevy_log::LogPlugin;
use mcrs_minecraft_engine_server::run_server_loop;
use mcrs_minecraft_network::{CompressedFrame, FrameBody};
use mcrs_minecraft_network_server::Upstream;
use mcrs_minecraft_server::MinecraftServerPlugins;

// A frame that is not compressed starts with 0, so the proxy can tell the two apart.
const LAYOUT_VERSION: u8 = 1;

fn id_in_front(frame: &CompressedFrame<'_>, body: &mut FrameBody) {
    body.bytes(&[LAYOUT_VERSION]);
    body.var_int(frame.id);
    body.var_int(frame.data_length);
    body.stream();
}

fn main() -> AppExit {
    let Some(Ok(proxy)) = std::env::args().nth(1).map(|proxy| proxy.parse::<IpAddr>()) else {
        eprintln!("usage: mcrs_minecraft_proxy_frames <address of the proxy>");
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
    server.network.login.online_mode = false;
    // The header gives the address of the player. Without it, the login limits count all players
    // of the proxy as one address.
    server.network.upstreams = vec![
        Upstream::new(proxy)
            .with_proxy_header()
            .with_frame_hook(id_in_front),
    ];
    "flat".clone_into(&mut server.worlds.preset);

    let mut app = App::new();
    app.add_plugins((LogPlugin::default(), server));
    run_server_loop(app)
}
