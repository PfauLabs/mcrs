//! The smallest server for a lobby: players join, see the map and each other, chat and run
//! commands. The map does not change and no mob, item or attack exists.
//!
//! Run it with `cargo run -p mcrs_minecraft_server --example lobby [port] [world folder]`.

use bevy_app::{App, AppExit, PluginGroup, PluginGroupBuilder};
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_block::BlockBreakPlugin;
use mcrs_minecraft_engine_column_streams::LiveColumnsPlugin;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_dimensions::DimensionTemplate;
use mcrs_minecraft_engine_player::PlayerSwingBroadcastPlugin;
use mcrs_minecraft_engine_server::{DimensionAssetsPlugin, WorldFolder, run_server_loop};
use mcrs_minecraft_server::{
    MinecraftServerPlugins, VanillaBlockPlacePlugin, VanillaBlocksPlugin, VanillaDeathDropsPlugin,
    VanillaDeathMessagesPlugin, VanillaEntityPhysicsPlugin, VanillaEnvironmentDamagePlugin,
    VanillaFallingBlockPlugin, VanillaItemEntityPlugin, VanillaMobLootPlugin, VanillaMobsPlugins,
    VanillaPlayerAttackPlugin, VanillaSwingPlugin,
};
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_vanilla_worldgen::{StructuresPlugin, WorldGenPlugin};
use mcrs_minecraft_worldgen_flat::FlatGenerator;

fn lobby(server: MinecraftServerPlugins) -> PluginGroupBuilder {
    VanillaMobsPlugins::disable_in(server.build())
        // The map is finished: the flat generator of the overworld has no layers, so a column that
        // the world folder does not have is air.
        .disable::<WorldGenPlugin>()
        .disable::<StructuresPlugin>()
        // Players keep no column live, so the server only streams the columns. A join and a
        // respawn hold the columns of the place that they search, and then release them.
        .disable::<LiveColumnsPlugin>()
        // Nobody changes a block. These four go together: each of the last three refuses to start
        // without the block simulation of `VanillaBlocksPlugin`.
        .disable::<VanillaBlocksPlugin>()
        .disable::<BlockBreakPlugin>()
        .disable::<VanillaBlockPlacePlugin>()
        .disable::<VanillaFallingBlockPlugin>()
        // Nothing but a player moves. With these plugins the motion pass goes too.
        .disable::<VanillaMobLootPlugin>()
        .disable::<VanillaEntityPhysicsPlugin>()
        // This plugin also holds the inventory of a player.
        .disable::<VanillaItemEntityPlugin>()
        .disable::<InventoryPersistencePlugin>()
        // Nobody is hurt.
        .disable::<VanillaPlayerAttackPlugin>()
        .disable::<VanillaEnvironmentDamagePlugin>()
        .disable::<VanillaDeathDropsPlugin>()
        .disable::<VanillaDeathMessagesPlugin>()
        // Players do not see the arms of the others swing.
        .disable::<VanillaSwingPlugin>()
        .disable::<PlayerSwingBroadcastPlugin>()
        // No plugin of this server reads an asset in a dimension world.
        .disable::<DimensionAssetsPlugin>()
}

fn main() -> anyhow::Result<AppExit> {
    tracing_subscriber::fmt().init();
    let mut args = std::env::args().skip(1);
    let port: u16 = args.next().map_or(Ok(25565), |port| port.parse())?;
    let runtime = tokio::runtime::Runtime::new()?;
    let _entered = runtime.enter();

    let mut server = MinecraftServerPlugins::default();
    server.core.asset_path = mcrs_minecraft_fixtures::workspace_root()
        .map(|root| root.join("assets").display().to_string());
    server.network.bind_address.set_port(port);
    server.network.login_mode = LoginMode::Offline;
    server.worlds.world = args
        .next()
        .map(|folder| WorldFolder::ReadOnly(folder.into()));
    let empty = DimensionTemplate::new(FlatGenerator::default());
    server.worlds.dimensions = Some([(OVERWORLD.into(), empty)].into());

    let mut app = App::new();
    app.add_plugins(lobby(server));
    Ok(run_server_loop(app))
}
