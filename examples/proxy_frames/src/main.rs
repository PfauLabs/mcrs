use std::net::IpAddr;

use bevy_app::{App, AppExit};
use bevy_log::LogPlugin;
use mcrs_minecraft_engine_connection::LoginMode;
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
    let proxy = match std::env::args().nth(1).as_deref() {
        Some("any") => Some(Upstream::any()),
        Some(address) => address.parse::<IpAddr>().ok().map(Upstream::new),
        None => None,
    };
    let Some(proxy) = proxy else {
        eprintln!("usage: mcrs_minecraft_proxy_frames <address of the proxy, or any>");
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
    server.network.login_mode = LoginMode::Offline;
    // The header gives the address of the player. Without it, the limits for one address do not
    // apply to the players of the proxy.
    server.network.upstreams = vec![proxy.with_proxy_header().with_frame_hook(id_in_front)];
    "flat".clone_into(&mut server.worlds.preset);

    let mut app = App::new();
    app.add_plugins((LogPlugin::default(), server));
    run_server_loop(app)
}
