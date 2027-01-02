use std::ffi::OsString;

use bevy_app::{App, AppExit, Plugins};
use bevy_log::LogPlugin;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_server::run_server_loop;
use mcrs_minecraft_server::MinecraftServerPlugins;

const DEFAULT_PORT: u16 = 25565;

/// Reads the port argument of an example. A present argument that is not a port gives `None`.
#[must_use]
pub fn port(argument: Option<OsString>) -> Option<u16> {
    argument.map_or(Some(DEFAULT_PORT), |port| port.to_str()?.parse().ok())
}

/// Runs a server on `port` over the flat preset, with `plugins` added. A player joins without
/// an account. `configure` changes the settings before the server starts.
pub fn run<M>(
    port: u16,
    configure: impl FnOnce(&mut MinecraftServerPlugins),
    plugins: impl Plugins<M>,
) -> AppExit {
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
    configure(&mut server);

    let mut app = App::new();
    app.add_plugins((LogPlugin::default(), server));
    app.add_plugins(plugins);
    run_server_loop(app)
}
