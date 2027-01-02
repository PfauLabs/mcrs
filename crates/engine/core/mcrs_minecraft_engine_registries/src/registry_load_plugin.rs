use crate::asset_reader_packs::AssetReaderPacks;
use crate::install_registries::install_registries;
use crate::item_definitions::load_items;
use crate::selected_packs::SelectedPacks;
use crate::world_clock_plugin::WorldClockPlugin;
use bevy_app::{App, AppExit, Plugin, PostStartup};
use bevy_asset::AssetServer;
use bevy_ecs::prelude::*;
use bevy_state::prelude::*;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_assets::packs::PACK_FILES;
use mcrs_minecraft_datapack::Level;
use mcrs_minecraft_registries::Diagnostics;
use mcrs_minecraft_registry_load::{ErrorChain, Loaded, load_stacked};

pub struct RegistryLoadPlugin;

impl Plugin for RegistryLoadPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(WorldClockPlugin);
        app.add_systems(PostStartup, start_loading_data_pack)
            .add_systems(OnEnter(AppState::LoadingDataPack), freeze_worldgen)
            .add_systems(OnEnter(AppState::WorldgenFreeze), transition_to_playing);
    }

    fn finish(&self, app: &mut App) {
        if let Err(error) = install(app.world_mut()) {
            tracing::error!("the registries are unusable:\n{error}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn install(world: &mut World) -> Result<(), String> {
    let asset_server = world
        .get_resource::<AssetServer>()
        .cloned()
        .ok_or_else(|| "the app has no asset server".to_owned())?;
    let pack_files = asset_server
        .get_source(PACK_FILES)
        .map_err(|error| format!("asset source {PACK_FILES}: {error}"))?
        .reader();
    let path = std::path::Path::new("minecraft/version.json");
    bevy_tasks::block_on(mcrs_minecraft_assets::asset::read_whole(pack_files, path))
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            mcrs_minecraft_core::check_corpus_version(&bytes).map_err(|error| error.to_string())
        })
        .map_err(|error| format!("{}: {error}", path.display()))?;

    let additions = world
        .remove_resource::<mcrs_minecraft_registry_load::RegistryAdditions>()
        .unwrap_or_default();
    let started = bevy_platform::time::Instant::now();
    let loaded = load_stacked(&AssetReaderPacks(pack_files), additions)
        .map_err(|error| ErrorChain(&error).to_string())?;
    let Loaded {
        registries,
        diagnostics,
        stack,
    } = loaded;
    world.insert_resource(SelectedPacks {
        known: stack.known_packs().cloned().collect(),
        enabled_features: stack.enabled_features().clone(),
    });
    log_diagnostics(&diagnostics);
    tracing::info!(elapsed = ?started.elapsed(), "loaded registries");

    let (definitions, report) =
        crate::load_block_definitions(&asset_server).map_err(|error| error.to_string())?;
    tracing::info!(
        blocks = definitions.blocks().len(),
        states = report.states,
        permutations = report.permutations,
        shapes = report.shapes,
        bytes = report.table_bytes,
        elapsed = ?report.elapsed,
        "loaded block definitions"
    );
    let sound_set_registry = registries
        .registry::<mcrs_minecraft_sound::BlockSoundSet>()
        .ok_or_else(|| "the data pack registries hold no minecraft:block_sound_set".to_owned())?;
    let sound_sets =
        mcrs_minecraft_block::definition::BlockSoundSets::resolve(&definitions, |key| {
            let id = sound_set_registry.by_name(key.location())?;
            mcrs_minecraft_resource_id::Id::checked(id.number(), sound_set_registry.values().len())
        })
        .map_err(|key| format!("the block sound set {key} is not loaded"))?;
    let definitions = std::sync::Arc::new(definitions);
    let loaded =
        load_items(&asset_server, &registries, &definitions).map_err(|error| error.to_string())?;
    let (items, item_table) = (loaded.definitions, loaded.table);
    tracing::info!(items = items.len(), "loaded item definitions");
    world.insert_resource(sound_sets);
    install_registries(
        world,
        registries,
        mcrs_minecraft_block::definition::Blocks(definitions),
        mcrs_minecraft_item::Items(std::sync::Arc::new(items)),
    )
    .map_err(|error| error.to_string())?;
    world.insert_resource(item_table);
    Ok(())
}

pub fn transition_to_playing(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::Playing);
    tracing::info!("entering Playing state");
}

pub(crate) fn start_loading_data_pack(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::LoadingDataPack);
}

pub(crate) fn freeze_worldgen(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::WorldgenFreeze);
}

fn log_diagnostics(diagnostics: &Diagnostics) {
    for diagnostic in diagnostics.iter() {
        match diagnostic.level() {
            Level::Info => tracing::info!("{diagnostic}"),
            Level::Warning => tracing::warn!("{diagnostic}"),
            Level::Error => tracing::error!("{diagnostic}"),
        }
    }
}
