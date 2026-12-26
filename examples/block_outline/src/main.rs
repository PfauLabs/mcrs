mod ore_vein;

use std::net::ToSocketAddrs;

use bevy::asset::io::AssetSourceId;
use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use mcrs_minecraft_assets::packs::PackRoots;
use mcrs_minecraft_client::config::{Knobs, TerrainLimits};
use mcrs_minecraft_client::{ClientPlugins, ClientTerrainPlugin, CullKeys, vanilla};
use mcrs_minecraft_client_connection::JoinRequest;
use mcrs_minecraft_client_headless::ClientCorePlugins;
use mcrs_minecraft_client_jar::{ClientJar, Progress, vanilla_data};
use mcrs_minecraft_client_session::{ClientRegistriesPlugin, asset_source};
use mcrs_minecraft_client_terrain::block_outline::{BlockOutlinePlugin, VanillaOutlineRulePlugin};
use mcrs_minecraft_datapack::DirectoryPacks;
use mcrs_minecraft_render::block_outline::OutlineRenderPlugin;

use crate::ore_vein::OreVeinOutlinePlugin;

fn main() -> AppExit {
    let address = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:25565".to_owned());
    let Some(server) = address
        .to_socket_addrs()
        .ok()
        .and_then(|mut addresses| addresses.next())
    else {
        eprintln!("usage: mcrs_minecraft_block_outline_demo [host:port]");
        return AppExit::error();
    };
    let data_pack = match vanilla_data(
        &ClientJar::InstalledOrDownloaded,
        None,
        &Progress::default(),
    ) {
        Ok(directory) => directory,
        Err(error) => {
            eprintln!("the vanilla data pack: {error}");
            return AppExit::error();
        }
    };
    let assets = AssetPlugin::default().file_path;
    let knobs = Knobs::default();

    let mut app = App::new();
    app.insert_resource(knobs.clone());
    // Both asset sources must exist before `DefaultPlugins` builds the asset server.
    app.register_asset_source(
        AssetSourceId::Default,
        asset_source(&PackRoots {
            assets: assets.clone(),
            vanilla: data_pack.clone(),
        }),
    );
    vanilla::register(&mut app, Vec::new());
    app.add_plugins(DefaultPlugins)
        .add_plugins(ClientPlugins(knobs.clone()))
        .add_plugins(
            ClientCorePlugins {
                join: Some(JoinRequest {
                    server,
                    username: knobs.username(),
                    profile_id: None,
                    view_distance: knobs.view_distance(),
                }),
                account: None,
            }
            .set(ClientRegistriesPlugin {
                local_corpus: Some(DirectoryPacks::new(
                    FileAssetReader::get_base_path().join(&assets),
                    data_pack,
                )),
                defer_definitions: false,
            }),
        )
        .add_plugins(ClientTerrainPlugin {
            limits: TerrainLimits::NATIVE,
            cull_keys: CullKeys::Unbound,
        })
        .add_plugins((
            OutlineRenderPlugin,
            VanillaOutlineRulePlugin,
            BlockOutlinePlugin,
            OreVeinOutlinePlugin,
        ));
    app.run()
}
