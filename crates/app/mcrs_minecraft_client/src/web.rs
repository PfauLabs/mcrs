use std::io::{self, Read};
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
use mcrs_minecraft_client_headless::ClientCorePlugins;
use mcrs_minecraft_client_player::player_at;
use mcrs_minecraft_client_session::GAME_CLIENTBOUND;
use mcrs_minecraft_client_terrain::block_outline::{BlockOutlinePlugin, VanillaOutlineRulePlugin};
use mcrs_minecraft_render::block_outline::OutlineRenderPlugin;

pub const CANVAS: &str = "#mcrs";

const BLOB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/web_assets.bin"));

const SPAWN: DVec3 = DVec3::new(0.5, 80.0, 0.5);

pub fn register_asset_source(app: &mut App) -> io::Result<()> {
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(BLOB).read_to_end(&mut raw)?;

    let root = Dir::default();
    let mut rest = raw.as_slice();
    let mut files = 0usize;
    while !rest.is_empty() {
        let name = str::from_utf8(take(&mut rest)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let bytes = take(&mut rest)?;
        root.insert_asset(Path::new(name), bytes.to_vec());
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
    Ok(())
}

fn take<'a>(rest: &mut &'a [u8]) -> io::Result<&'a [u8]> {
    let (len, tail) = rest
        .split_first_chunk()
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    let (taken, tail) = tail
        .split_at_checked(u32::from_le_bytes(*len) as usize)
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    *rest = tail;
    Ok(taken)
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
    if let Err(error) = register_asset_source(&mut app) {
        let message = format!("the baked assets do not unpack: {error}");
        web_sys::console::error_1(&message.into());
        return;
    }
    vanilla::register(&mut app, Vec::new());
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(window()),
        ..default()
    }))
    .add_plugins(ClientPlugins(knobs.clone()));

    let join = server(&knobs).map(|server| JoinRequest {
        server,
        username: knobs.username(),
        profile_id: None,
        view_distance: knobs.view_distance(),
    });
    let offline = join.is_none();
    app.add_plugins(
        ClientCorePlugins {
            join,
            account: None,
        }
        .set(ClientNetworkPlugin {
            holds_vanilla_pack: false,
            play: Some(GAME_CLIENTBOUND),
            account: None,
        }),
    );

    app.add_plugins(ClientTerrainPlugin {
        knobs: knobs.clone(),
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

    if offline {
        warn!(
            "no ?server=<https url>&cert=<sha-256 hex>: the browser draws sky only. \
             The server logs both at startup."
        );
        let rotation = knobs.look_override().unwrap_or_default();
        app.world_mut()
            .spawn(player_at(SPAWN, rotation.yaw(), rotation.pitch()));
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
