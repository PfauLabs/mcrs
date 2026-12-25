use bevy_app::{App, FixedPreUpdate, FixedUpdate, Last, PluginsState, SubApp};
use bevy_asset::AssetPlugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Res;
use bevy_ecs::world::{Mut, World};
use mcrs_engine_store::Backing;
use tracing::{error, warn};

use crate::assign_global_entity_id::assign_global_entity_id;
use crate::dim::DimSubAppHandle;
use crate::dim_cells::DimCells;
use crate::dim_tick::{DimInbox, drain_dim_inbox, inbox_holds_messages};
use crate::entity_id_ranges::EntityIdRanges;
use crate::own_players::{OwnPlayers, report_own_players};
use mcrs_minecraft_engine_block_update::{BlockPlaced, BlockSetRequest};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PlayerLanding};
use mcrs_minecraft_engine_channel::{
    CommandHandoff, DimMail, DimOpened, ForeignPlayers, JoinPrepared, ShutdownRequest,
};
use mcrs_minecraft_engine_dimension::{
    CellEntityIds, DimSpawnQueue, DimSpawnRequest, DimensionPlugins, DimensionTypeConfig,
    DimensionTypeId, HasSkyLight, HasWeather, LevelEntropy, WorldSave, WorldSource,
};
use mcrs_minecraft_engine_dimension::{RunningDimension, RunningDimensions};
use mcrs_minecraft_engine_player_flow::{DepartureRequests, OrderedPlayer};
use mcrs_minecraft_engine_shared::{DimInboxDrain, InboundPlayerSpawn, Weather};

use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::DimensionEnvironment;
use mcrs_minecraft_engine_block::{
    BlockBreakPlugin, BlockSimulationConfig, DimensionBlockRules, RandomTickSpeed,
};
use mcrs_minecraft_engine_column_lifecycle::{ColumnTraceLog, ColumnTraceSender};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_columns::{
    BlockHeightmapPredicates, ColumnStoreLink, ColumnStorePlugin, DimHeightmapPlugin,
};
use mcrs_minecraft_engine_player::DimPlayerPlugin;
use mcrs_minecraft_engine_player::PlayerTrackerPlugin;
use mcrs_minecraft_engine_section::ColumnLifecycleSet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::{
    DimensionBuild, DimensionBuilders, DimensionBundle, DimensionHostBuilder, DimensionPlugin,
    StageHosts, WorldPlacement, run_schedules_on_one_thread,
};
use mcrs_minecraft_random_tick::RandomTickTable;
use mcrs_minecraft_region_disk::{RegionDisk, quarantine_dir, region_dir};
use mcrs_minecraft_region_file::{RecordCompression, SynchronousWrites};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_key::biome_keys::THE_VOID;
use mcrs_minecraft_worldgen_key::registry_keys::BIOME;

fn spawn_dim_subapp(app: &mut App, request: &DimSpawnRequest) -> Result<Entity, DimSpawnError> {
    let unknown = || UnknownDimensionType {
        dimension: request.dimension.as_str().to_owned(),
        dimension_type: request.dimension_type.number(),
    };
    let (type_config, has_sky, has_weather) = {
        let file = app
            .world()
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| registries.registry::<DimensionTypeFile>())
            .and_then(|types| {
                let id = mcrs_minecraft_resource_id::Id::checked(
                    request.dimension_type.number(),
                    types.len(),
                )?;
                types.get(id)
            })
            .ok_or_else(unknown)?;
        let (dimension_type, environment) = file.split();
        (
            DimensionTypeConfig::of(file),
            dimension_type.has_skylight,
            DimensionEnvironment::of(&request.dimension, &dimension_type, &environment)
                .can_have_weather,
        )
    };

    let roots = app
        .world()
        .get_resource::<mcrs_minecraft_assets::packs::PackRoots>()
        .cloned()
        .ok_or(DimSpawnError::NoPackRoots)?;
    let layering = app
        .world()
        .get_resource::<mcrs_minecraft_assets::packs::PackLayering>()
        .cloned()
        .ok_or(DimSpawnError::NoPackRoots)?;

    let layout = type_config.layout().ok_or(DimSpawnError::NoColumnExtent)?;
    let rules = app
        .world()
        .get_resource::<DimensionBlockRules>()
        .copied()
        .filter(|_| app.world().contains_resource::<Baked<RandomTickTable>>())
        .ok_or(DimSpawnError::NoBlockRules)?;
    let disk = column_disk(app.world(), request, layout)?;

    let label_entity = app
        .world_mut()
        .spawn((
            DimSubAppHandle,
            request.dimension.clone(),
            DimensionTypeId(request.dimension_type),
        ))
        .id();

    app.world_mut()
        .write_message(DimOpened { dim: label_entity });
    let first_weather_dimension = has_weather
        && !app
            .world()
            .get_resource::<RunningDimensions>()
            .is_some_and(|running| running.iter().any(|dimension| dimension.has_weather));
    if first_weather_dimension
        && let Some(mut weather) = app.world_mut().get_resource_mut::<Weather>()
    {
        let level = weather.initial_level();
        weather.set_if_neq(Weather { level, ..*weather });
    }
    app.world_mut()
        .get_resource_or_init::<RunningDimensions>()
        .insert(RunningDimension {
            label: label_entity,
            key: request.dimension.clone(),
            dimension_type: request.dimension_type,
            has_weather,
        });

    let traces_columns = app.world().contains_resource::<ColumnTraceSender>();
    let cell = CellContext {
        type_config,
        layout,
        has_sky,
        has_weather,
        roots,
        layering,
        label_entity,
        traces_columns,
        rules,
    };
    let sub_app = build_cell_sub_app(app, request, &cell);
    land_cell_sub_app(app, request, &cell, sub_app);
    app.world_mut()
        .try_resource_scope(|host, mut cells: Mut<DimCells>| {
            cells.set_disk(label_entity, disk, StageHosts::of(host).stores);
        });
    Ok(label_entity)
}

struct CellContext {
    type_config: DimensionTypeConfig,
    layout: ColumnLayout,
    has_sky: bool,
    has_weather: bool,
    roots: mcrs_minecraft_assets::packs::PackRoots,
    layering: mcrs_minecraft_assets::packs::PackLayering,
    label_entity: Entity,
    traces_columns: bool,
    rules: DimensionBlockRules,
}

fn build_cell_sub_app(app: &mut App, request: &DimSpawnRequest, cell: &CellContext) -> SubApp {
    let &CellContext {
        type_config,
        has_sky,
        label_entity,
        traces_columns,
        ..
    } = cell;
    let roots = &cell.roots;
    let layering = &cell.layering;
    let mut sub_app = SubApp::new();
    if let Some(mut codecs) = app
        .world_mut()
        .get_resource_mut::<mcrs_minecraft_engine_shared::PersistedRegistry>()
    {
        sub_app.insert_resource(codecs.close_and_copy());
    }
    mcrs_minecraft_engine_registries::copy_registries(app.world(), sub_app.world_mut());

    sub_app.init_resource::<DimInbox>();

    register_cell_messages(&mut sub_app);

    sub_app.init_resource::<mcrs_minecraft_engine_session::DimPlayerIndex>();
    let mut entity_ids = CellEntityIds::default();
    if let Some(range) = app
        .world_mut()
        .get_resource_or_init::<EntityIdRanges>()
        .grant()
    {
        entity_ids.add(range);
    } else {
        error!("no global entity ids remain for a new dimension");
    }
    sub_app.insert_resource(entity_ids);
    sub_app.add_observer(assign_global_entity_id);
    if traces_columns {
        sub_app.init_resource::<ColumnTraceLog>();
    }
    sub_app.insert_resource(mcrs_minecraft_engine_dimension::DimensionLabel(
        label_entity,
    ));

    add_inbox_systems(&mut sub_app);
    sub_app.add_plugins(DimensionPlugin);
    sub_app.init_resource::<bevy_ecs::reflect::AppTypeRegistry>();
    sub_app
        .world_mut()
        .get_resource_or_init::<bevy_asset::io::AssetSourceBuilders>()
        .insert(
            bevy_asset::io::AssetSourceId::Default,
            mcrs_minecraft_assets::packs::layered_file_source(roots, layering),
        );
    sub_app.add_plugins(AssetPlugin {
        watch_for_changes_override: Some(false),
        file_path: roots.assets.clone(),
        ..AssetPlugin::default()
    });
    sub_app.add_plugins(PlayerTrackerPlugin);
    let config = app
        .world()
        .get_resource::<BlockSimulationConfig>()
        .copied()
        .unwrap_or_default();
    sub_app.insert_resource(config);
    cell.rules.add_to(&mut sub_app);
    sub_app.add_plugins((BlockBreakPlugin, DimPlayerPlugin));
    sub_app.add_plugins(DimHeightmapPlugin);
    sub_app.add_plugins(ColumnStorePlugin::<ColumnStreams>::default());

    copy_host_resources(app.world(), &mut sub_app);
    if let Some(entropy) = app.world().get_resource::<LevelEntropy>() {
        sub_app.insert_resource(entropy.level_random(request.dimension.as_str()));
    }

    let build = DimensionBuild {
        dimension: &request.dimension,
        type_config,
        has_sky_light: has_sky,
    };
    if let Some(builders) = app.world().get_resource::<DimensionBuilders>() {
        builders.build(app.world(), &build, &mut sub_app);
    }
    let hosts: Vec<DimensionHostBuilder> = app
        .world()
        .get_resource::<DimensionBuilders>()
        .map(|builders| builders.hosts().to_vec())
        .unwrap_or_default();
    for host in hosts {
        host(app.world_mut(), label_entity, &build, sub_app.world());
    }
    switch_generation(
        app.world(),
        request,
        cell.layout,
        label_entity,
        &mut sub_app,
    );
    if let Some(plugins) = app.world().get_resource::<DimensionPlugins>() {
        plugins.build(&request.dimension, &mut sub_app);
    }

    sub_app
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GenerationClaim;

fn switch_generation(
    host: &World,
    request: &DimSpawnRequest,
    layout: ColumnLayout,
    label: Entity,
    sub_app: &mut SubApp,
) {
    let Some(mut store) = sub_app.world_mut().get_resource_mut::<ColumnStoreLink>() else {
        return;
    };
    if host.get::<GenerationClaim>(label).is_some() {
        store.generate_through_world();
        return;
    }
    let dimension = request.dimension.as_str();
    warn!(
        dimension,
        "no generator claims this dimension; a column that is not saved is air"
    );
    let the_void = host
        .get_resource::<CurrentRegistries>()
        .and_then(|registries| registries.id_of(BIOME.location(), THE_VOID.location()));
    let biome = the_void.and_then(|id| u8::try_from(id).ok());
    if biome.is_none() {
        warn!(
            dimension,
            ?the_void,
            "minecraft:the_void has no biome id below 256; the columns of air take the biome 0"
        );
    }
    store.fill_missing_with_air(layout, biome.unwrap_or_default());
}

fn land_cell_sub_app(
    app: &mut App,
    request: &DimSpawnRequest,
    cell: &CellContext,
    mut sub_app: SubApp,
) {
    let &CellContext {
        type_config,
        has_sky,
        has_weather,
        label_entity,
        ..
    } = cell;
    let dim_entity = sub_app
        .world_mut()
        .spawn((
            DimensionBundle::new(request.dimension.clone(), type_config),
            DimensionTypeId(request.dimension_type),
        ))
        .id();
    if has_sky {
        sub_app
            .world_mut()
            .entity_mut(dim_entity)
            .insert(HasSkyLight);
    }
    if has_weather {
        sub_app
            .world_mut()
            .entity_mut(dim_entity)
            .insert(HasWeather);
    }

    let waiting = std::time::Instant::now();
    let mut warned = false;
    while sub_app.plugins_state() == PluginsState::Adding {
        bevy_tasks::tick_global_task_pools_on_main_thread();
        std::thread::yield_now();
        if !warned && waiting.elapsed() > std::time::Duration::from_secs(10) {
            warn!(
                dim = request.dimension.as_str(),
                "a plugin of this dimension is not ready after 10 s; the server waits for it"
            );
            warned = true;
        }
    }
    sub_app.finish();
    sub_app.cleanup();
    if app.world().get_resource::<WorldPlacement>() == Some(&WorldPlacement::Inline) {
        run_schedules_on_one_thread(sub_app.world_mut());
    }
    app.init_resource::<DimCells>();
    app.world_mut()
        .resource_scope(|host, mut cells: Mut<DimCells>| {
            let hosts = StageHosts::of(host);
            cells.add(label_entity, sub_app, hosts.cells, hosts.stores);
        });
}

fn register_cell_messages(sub_app: &mut SubApp) {
    sub_app.add_message::<OutboundPlayerPacket>();
    sub_app.add_message::<PlayerLanding>();
    sub_app.add_message::<JoinPrepared>();
    sub_app.add_message::<InboundPlayerSpawn>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::InboundPlayerDespawn>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::OutboundPlayerLeft>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::OutboundPlayerReleased>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::InboundPlayerPacket>();
    sub_app.add_message::<mcrs_minecraft_engine_tab_list::OutboundTabPlayer>();
    sub_app.add_message::<mcrs_minecraft_engine_player_flow::PlayerTransfer>();
    sub_app.add_message::<mcrs_minecraft_engine_entity::ChangeDimensionRequest>();
    sub_app.add_message::<OrderedPlayer>();
    sub_app.add_message::<CommandHandoff>();
    sub_app.add_message::<ShutdownRequest>();
    sub_app.init_resource::<DimMail>();
    sub_app.init_resource::<DepartureRequests>();
    sub_app.init_resource::<ForeignPlayers>();
    sub_app.init_resource::<OwnPlayers>();
    sub_app.add_systems(Last, report_own_players);
    sub_app.add_message::<BlockSetRequest>();
    sub_app.add_message::<BlockPlaced>();
}

fn add_inbox_systems(sub_app: &mut SubApp) {
    sub_app.configure_sets(
        FixedPreUpdate,
        (
            DimInboxDrain::Before,
            DimInboxDrain::Drain,
            DimInboxDrain::After,
        )
            .chain(),
    );
    sub_app.add_systems(
        FixedPreUpdate,
        drain_dim_inbox
            .run_if(inbox_holds_messages)
            .in_set(DimInboxDrain::Drain),
    );
    sub_app.add_systems(
        FixedUpdate,
        mcrs_minecraft_engine_columns::prime_column_heightmaps
            .run_if(heightmaps_pending)
            .in_set(TickSet::Project)
            .after(ColumnLifecycleSet)
            .before(mcrs_minecraft_engine_columns::ColumnStreamSet),
    );
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn heightmaps_pending(
    pending: Res<mcrs_minecraft_engine_columns::PendingColumnHeightmaps>,
) -> bool {
    !pending.0.is_empty()
}

#[derive(Debug, thiserror::Error)]
#[error(
    "dimension {dimension} names dimension type {dimension_type}, which the loaded registry does not hold"
)]
pub struct UnknownDimensionType {
    pub dimension: String,
    pub dimension_type: u16,
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DimSpawnError {
    #[error(transparent)]
    UnknownDimensionType(#[from] UnknownDimensionType),
    #[error("the host registered no pack roots for a dimension's assets to read")]
    NoPackRoots,
    #[error("the world has a save but no block table for its region files")]
    NoBlocks,
    #[error("the block tables are not baked; finish and clean up the app before a dimension opens")]
    NoBlockRules,
    #[error("the dimension type gives no column extent")]
    NoColumnExtent,
    #[error("the dimension key leaves the world save")]
    DimensionOutsideSave,
    #[error("the world is read from one folder and written to another")]
    TwoFolders,
}

fn copy_host_resources(host: &World, sub_app: &mut SubApp) {
    let default_op_level = host
        .get_resource::<mcrs_minecraft_engine_shared::DefaultOpLevel>()
        .copied()
        .unwrap_or_default();
    sub_app.insert_resource(default_op_level);
    let default_game_mode = host
        .get_resource::<mcrs_minecraft_engine_shared::DefaultGameMode>()
        .copied()
        .unwrap_or_default();
    sub_app.insert_resource(default_game_mode);
    if let Some(predicates) = host.get_resource::<BlockHeightmapPredicates>() {
        sub_app.insert_resource(predicates.clone());
    }
    if let Some(save) = host.get_resource::<WorldSave>() {
        sub_app.insert_resource(save.clone());
    }
    if let Some(spawn) = host.get_resource::<mcrs_minecraft_engine_shared::SpawnOverride>() {
        sub_app.insert_resource(*spawn);
    }
    if let Some(spawn) = host.get_resource::<mcrs_minecraft_engine_shared::SavedSpawn>() {
        sub_app.insert_resource(spawn.clone());
    }
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_environment::WorldClocks>()
            .cloned()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_environment::AdvanceTime>()
            .copied()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_engine_shared::Weather>()
            .copied()
            .unwrap_or_default(),
    );
    if let Some(difficulty) = host.get_resource::<mcrs_minecraft_core::WorldDifficulty>() {
        sub_app.insert_resource(*difficulty);
    }
    if let Some(owner) = host.get_resource::<mcrs_minecraft_engine_shared::WorldHost>() {
        sub_app.insert_resource(owner.clone());
    }
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_engine_bus::GameTime>()
            .copied()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_engine_shared::OpList>()
            .cloned()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_engine_access::Whitelist>()
            .cloned()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_engine_access::BanList>()
            .cloned()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<RunningDimensions>()
            .cloned()
            .unwrap_or_default(),
    );
    sub_app.insert_resource(
        host.get_resource::<mcrs_minecraft_engine_dimension::GameRules>()
            .cloned()
            .unwrap_or_default(),
    );
    if let Some(keys) = host.get_resource::<mcrs_minecraft_profile_key::ServicesKeys>() {
        sub_app.insert_resource(keys.clone());
    }
    if let Some(pace) = host.get_resource::<mcrs_minecraft_engine_tick::TickPace>() {
        sub_app.insert_resource(pace.state());
    }
    sub_app.insert_resource(
        host.get_resource::<RandomTickSpeed>()
            .copied()
            .unwrap_or_default(),
    );
    if let Some(seed) = host.get_resource::<mcrs_minecraft_random::WorldSeed>() {
        sub_app.insert_resource(*seed);
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChunkRecordCompression(pub RecordCompression);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SynchronousChunkWrites(pub SynchronousWrites);

fn column_disk(
    world: &World,
    request: &DimSpawnRequest,
    layout: ColumnLayout,
) -> Result<Backing<RegionDisk>, DimSpawnError> {
    let Some(source) = world.get_resource::<WorldSource>() else {
        return Ok(Backing::None);
    };
    let blocks = world
        .get_resource::<Blocks>()
        .ok_or(DimSpawnError::NoBlocks)?;
    let registries =
        world
            .get_resource::<CurrentRegistries>()
            .ok_or_else(|| UnknownDimensionType {
                dimension: request.dimension.as_str().to_owned(),
                dimension_type: request.dimension_type.number(),
            })?;
    let dir =
        region_dir(&source.0, &request.dimension).ok_or(DimSpawnError::DimensionOutsideSave)?;
    let sync = world
        .get_resource::<SynchronousChunkWrites>()
        .copied()
        .unwrap_or_default();
    let compression = world
        .get_resource::<ChunkRecordCompression>()
        .copied()
        .unwrap_or_default();
    let mut disk = RegionDisk::new(dir, layout, blocks.clone(), (**registries).clone())
        .with_synchronous_writes(sync.0)
        .with_record_compression(compression.0);
    let Some(save) = world.get_resource::<WorldSave>() else {
        return Ok(Backing::ReadOnly(disk));
    };
    if save.0 != source.0 {
        return Err(DimSpawnError::TwoFolders);
    }
    if let Some(quarantine) = quarantine_dir(&save.0, &request.dimension) {
        disk = disk.with_quarantine(quarantine);
    }
    Ok(Backing::ReadWrite(disk))
}

pub fn drain_dim_spawn_queue(app: &mut App) {
    let Some(mut queue) = app.world_mut().get_resource_mut::<DimSpawnQueue>() else {
        return;
    };
    let requests: Vec<DimSpawnRequest> = std::mem::take(&mut queue.0);
    if requests.is_empty() {
        return;
    }
    for request in requests {
        if let Err(error) = spawn_dim_subapp(app, &request) {
            error!(%error, "a dimension was not spawned");
        }
    }
}
