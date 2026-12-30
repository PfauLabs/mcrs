use std::io::Read;
use std::path::Path;

use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::asset::io::{AssetSourceBuilder, AssetSourceId};
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_assets::packs::PackLayers;
use mcrs_minecraft_client_connection::{ClientNetworkPlugin, JoinRequest};
use mcrs_minecraft_network::browser::target_from_query;

use crate::config::{Knobs, TerrainLimits};
use crate::{ClientPlugins, ClientTerrainPlugin, CullKeys, vanilla};
use mcrs_minecraft_client_local_player::block_breaking::BlockBreakingPlugin;
use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, TICKS_PER_SECOND, player_at};
use mcrs_minecraft_client_session::ClientRegistriesPlugin;
use mcrs_minecraft_client_terrain::block_outline::{BlockOutlinePlugin, VanillaOutlineRulePlugin};
use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
use mcrs_minecraft_client_world::hotbar_sync::HotbarSyncPlugin;
use mcrs_minecraft_client_world_time::WorldTimePlugin;
use mcrs_minecraft_inventory_predict::InventoryPredictPlugin;
use mcrs_minecraft_render::block_outline::OutlineRenderPlugin;

pub const CANVAS: &str = "#mcrs";

const BLOB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/web_assets.bin"));

const SPAWN: DVec3 = DVec3::new(0.5, 80.0, 0.5);

pub fn register_asset_source(app: &mut App) {
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(BLOB)
        .read_to_end(&mut raw)
        .expect("the baked asset blob decompresses");

    let root = Dir::default();
    let mut rest = raw.as_slice();
    let mut files = 0usize;
    while !rest.is_empty() {
        let (name, tail) = take(rest);
        let (bytes, tail) = take(tail);
        root.insert_asset(
            Path::new(std::str::from_utf8(name).expect("asset paths are utf-8")),
            bytes.to_vec(),
        );
        rest = tail;
        files += 1;
    }
    info!(files, bytes = raw.len(), "unpacked baked assets");

    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(PackLayers::new(Box::new(MemoryAssetReader {
                root: root.clone(),
            })))
        }),
    );
}

fn take(bytes: &[u8]) -> (&[u8], &[u8]) {
    let (len, rest) = bytes.split_at(4);
    let len = u32::from_le_bytes(len.try_into().unwrap()) as usize;
    rest.split_at(len)
}

fn server(knobs: &Knobs) -> Option<mcrs_minecraft_client_connection::ServerAddress> {
    let (url, hash) = (knobs.server()?, knobs.server_certificate()?);
    match target_from_query(url, hash) {
        Ok(target) => Some(target),
        Err(error) => {
            error!("?cert={hash}: {error}");
            None
        }
    }
}

fn query_knobs() -> Knobs {
    let Some(entries) = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .and_then(|search| web_sys::UrlSearchParams::new_with_str(&search).ok())
        .and_then(|params| web_sys::js_sys::try_iter(&params).ok()?)
    else {
        return Knobs::default();
    };
    let knobs = entries.filter_map(|entry| {
        let entry = web_sys::js_sys::Array::from(&entry.ok()?);
        let (name, value) = (entry.get(0).as_string()?, entry.get(1).as_string()?);
        let lowercase = !name.bytes().any(|byte| byte.is_ascii_uppercase());
        (lowercase && !value.is_empty()).then(|| (name.to_ascii_uppercase(), value))
    });
    Knobs::new(knobs, false, None)
}

pub fn run() {
    console_error_panic_hook::set_once();

    let knobs = query_knobs();

    let mut app = App::new();
    app.insert_resource(knobs.clone());
    register_asset_source(&mut app);
    vanilla::register(&mut app, Vec::new());
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(window()),
        ..default()
    }))
    .add_plugins(ClientPlugins(knobs.clone()))
    .add_plugins((
        ClientPlayerPlugin,
        LocalPlayerPlugin,
        ClientWorldPlugin,
        BlockBreakingPlugin,
        HotbarSyncPlugin,
        ClientRegistriesPlugin::default(),
        WorldTimePlugin,
        InventoryPredictPlugin,
    ))
    .insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND));

    app.add_plugins(ClientTerrainPlugin {
        limits: TERRAIN_LIMITS,
        cull_keys: CullKeys::Bound,
    });
    app.add_plugins((
        OutlineRenderPlugin,
        VanillaOutlineRulePlugin,
        BlockOutlinePlugin,
    ));
    #[cfg(feature = "dev")]
    app.add_plugins(mcrs_minecraft_client_dev::DevPlugin {
        preselected_world: None,
        knobs: knobs.dev(),
    });

    match server(&knobs) {
        Some(server) => {
            app.add_plugins(ClientNetworkPlugin {
                holds_vanilla_pack: false,
                play: Some(mcrs_minecraft_client_session::GAME_CLIENTBOUND),
                account: None,
            });
            let join = JoinRequest {
                server,
                username: knobs.username(),
                profile_id: None,
                view_distance: knobs.view_distance(),
            };
            app.add_systems(Startup, move |mut requests: MessageWriter<JoinRequest>| {
                requests.write(join.clone());
            });
            app.add_plugins(mcrs_minecraft_client_column_cache::ColumnCachePlugin::default());
            app.add_plugins(mcrs_minecraft_client_entity::ClientEntityPlugin);
            app.add_plugins(mcrs_minecraft_client_mob_effect::ClientMobEffectPlugin);
        }
        None => {
            warn!(
                "no ?server=<https url>&cert=<sha-256 hex>: the browser draws sky only. \
                 The server logs both at startup."
            );
            let rotation = knobs.look_override().unwrap_or_default();
            app.world_mut()
                .spawn(player_at(SPAWN, rotation.yaw(), rotation.pitch()));
        }
    }
    app.run();
}

const TERRAIN_LIMITS: TerrainLimits = TerrainLimits {
    arena_scale: 1,
    groups: 1 << 20,
    sections: 1 << 14,
};

pub fn window() -> Window {
    Window {
        canvas: Some(CANVAS.to_owned()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..default()
    }
}
