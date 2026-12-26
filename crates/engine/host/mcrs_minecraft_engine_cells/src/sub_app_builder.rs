use std::path::PathBuf;

use bevy_app::{FixedPreUpdate, FixedUpdate, Last, PluginsState, SubApp};
use bevy_asset::AssetPlugin;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use bevy_tasks::IoTaskPool;
use mcrs_engine_store::Backing;
use tracing::warn;

use crate::dim_tick::{DimInbox, drain_dim_inbox, inbox_holds_messages};
use crate::own_players::{OwnPlayers, report_own_players};
use crate::start_list::StartListUpdate;
use mcrs_minecraft_assets::packs::{PackLayering, PackRoots};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::DimensionEnvironment;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_block::{
    BlockBreakPlugin, BlockSimulationConfig, DimensionBlockRules, RandomTickSpeed,
};
use mcrs_minecraft_engine_block_update::{BlockPlaced, BlockSetRequest};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_channel::{
    CommandHandoff, DimMail, ForeignPlayers, JoinPrepared, ShutdownRequest,
};
use mcrs_minecraft_engine_column_lifecycle::{ColumnTraceLog, ColumnTraceSender};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_columns::{
    BlockHeightmapPredicates, ColumnStorePlugin, DimHeightmapPlugin,
};
use mcrs_minecraft_engine_dimension::{
    DimensionList, DimensionPlugins, DimensionTypeConfig, DimensionTypeId, EntityIdCounter,
    HasSkyLight, HasWeather, LevelEntropy, WorldSave, WorldSource,
};
use mcrs_minecraft_engine_dimensions::{
    DimSpawnRequest, DimensionError, DimensionOrders, DimensionStorage, GeneratorFailure,
    GeneratorType, GeneratorTypes,
};
use mcrs_minecraft_engine_player::DimPlayerPlugin;
use mcrs_minecraft_engine_player::PlayerTrackerPlugin;
use mcrs_minecraft_engine_player_flow::{DepartureRequests, OrderedPlayer};
use mcrs_minecraft_engine_section::ColumnLifecycleSet;
use mcrs_minecraft_engine_shared::{DimInboxDrain, InboundPlayerSpawn};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::{
    DimensionBuild, DimensionBuilders, DimensionBundle, DimensionPlugin, DimensionSeed, NotInSeed,
    WorldPlacement, run_schedules_on_one_thread,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random_tick::RandomTickTable;
use mcrs_minecraft_region_disk::{RegionDisk, quarantine_dir, region_dir};
use mcrs_minecraft_region_file::{RecordCompression, SynchronousWrites};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_save::{Autosave, DimensionFile, SaveError, write_dimension_file};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;

#[derive(Clone)]
pub(crate) struct DimensionFacts {
    pub(crate) dimension: ResourceKeyBuf<Dimension>,
    pub(crate) recipe: DimensionRecipe,
    pub(crate) autosave: Autosave,
    pub(crate) storage: DimensionStorage,
    pub(crate) type_config: DimensionTypeConfig,
    pub(crate) layout: ColumnLayout,
    pub(crate) has_sky: bool,
    pub(crate) has_weather: bool,
    pub(crate) generator: Option<GeneratorType>,
}

impl DimensionFacts {
    fn read(host: &World, request: &DimSpawnRequest) -> Result<Self, DimSpawnError> {
        let dimension_type = request.recipe.dimension_type;
        let file = host
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| registries.registry::<DimensionTypeFile>())
            .and_then(|types| types.get(Id::checked(dimension_type.number(), types.len())?))
            .ok_or_else(|| UnknownDimensionType {
                dimension: request.dimension.as_str().to_owned(),
                dimension_type: dimension_type.number(),
            })?;
        let (dimension_type, environment) = file.split();
        let type_config = DimensionTypeConfig::of(file);
        Ok(Self {
            dimension: request.dimension.clone(),
            recipe: request.recipe.clone(),
            autosave: request.autosave,
            storage: request.storage.clone(),
            type_config,
            layout: type_config.layout().ok_or(DimSpawnError::NoColumnExtent)?,
            has_sky: dimension_type.has_skylight,
            has_weather: DimensionEnvironment::of(
                &request.dimension,
                &dimension_type,
                &environment,
            )
            .can_have_weather,
            generator: generator_row(host, &request.recipe.generator)?,
        })
    }

    pub(crate) fn build(&self) -> DimensionBuild<'_> {
        DimensionBuild {
            dimension: &self.dimension,
            type_config: self.type_config,
            has_sky_light: self.has_sky,
        }
    }
}

fn generator_row(
    host: &World,
    generator: &ChunkGenerator,
) -> Result<Option<GeneratorType>, DimSpawnError> {
    let row = host
        .get_resource::<GeneratorTypes>()
        .and_then(|types| types.get(generator.location()));
    if row.is_none() && !is_claimed_without_a_row(generator) {
        return Err(DimSpawnError::NoGeneratorType(generator.clone()));
    }
    Ok(row)
}

fn is_claimed_without_a_row(generator: &ChunkGenerator) -> bool {
    matches!(generator, ChunkGenerator::Noise(_))
}

pub(crate) struct CollectedDimension {
    pub(crate) facts: DimensionFacts,
    pub(crate) disk: Backing<RegionDisk>,
    pub(crate) parts: DimensionParts,
}

pub(crate) struct DimensionParts {
    facts: DimensionFacts,
    sub_app: SubApp,
    roots: PackRoots,
    layering: PackLayering,
    rules: DimensionBlockRules,
    seed: DimensionSeed,
    builders: DimensionBuilders,
    plugins: DimensionPlugins,
    first_writes: FirstWrites,
}

#[derive(Debug)]
pub(crate) struct NewDimensionFile {
    pub(crate) folder: PathBuf,
    pub(crate) file: DimensionFile,
    pub(crate) registries: Registries,
}

impl NewDimensionFile {
    async fn write(self) -> Result<(), SaveError> {
        IoTaskPool::get()
            .spawn(async move { write_dimension_file(&self.folder, &self.file, &self.registries) })
            .await
    }
}

#[derive(Default)]
pub(crate) struct FirstWrites {
    pub(crate) dimension: Option<NewDimensionFile>,
    pub(crate) start_list: Option<StartListUpdate>,
}

impl FirstWrites {
    async fn write(self) -> Result<(), SaveError> {
        if let Some(dimension) = self.dimension {
            dimension.write().await?;
        }
        if let Some(start_list) = self.start_list {
            start_list.write().await?;
        }
        Ok(())
    }
}

pub(crate) fn collect_dimension(
    host: &mut World,
    request: &DimSpawnRequest,
    first_writes: FirstWrites,
) -> Result<CollectedDimension, DimSpawnError> {
    let facts = DimensionFacts::read(host, request)?;
    let roots = host
        .get_resource::<PackRoots>()
        .cloned()
        .ok_or(DimSpawnError::NoPackRoots)?;
    let layering = host
        .get_resource::<PackLayering>()
        .cloned()
        .ok_or(DimSpawnError::NoPackRoots)?;
    let rules = host
        .get_resource::<DimensionBlockRules>()
        .copied()
        .filter(|_| host.contains_resource::<Baked<RandomTickTable>>())
        .ok_or(DimSpawnError::NoBlockRules)?;
    let disk = column_disk(host, request, facts.layout)?;
    let sub_app = start_sub_app(host, &facts);
    let builders = host
        .get_resource::<DimensionBuilders>()
        .cloned()
        .unwrap_or_default();
    let parts = DimensionParts {
        facts: facts.clone(),
        sub_app,
        roots,
        layering,
        rules,
        seed: builders.collect(host),
        builders,
        plugins: host
            .get_resource::<DimensionPlugins>()
            .cloned()
            .unwrap_or_default(),
        first_writes,
    };
    Ok(CollectedDimension { facts, disk, parts })
}

pub(crate) fn world_placement(host: &World) -> WorldPlacement {
    host.get_resource::<WorldPlacement>()
        .copied()
        .unwrap_or(WorldPlacement::Inline)
}

fn start_sub_app(host: &mut World, facts: &DimensionFacts) -> SubApp {
    let mut sub_app = SubApp::new();
    if let Some(mut codecs) =
        host.get_resource_mut::<mcrs_minecraft_engine_shared::PersistedRegistry>()
    {
        sub_app.insert_resource(codecs.close_and_copy());
    }
    mcrs_minecraft_engine_registries::copy_registries(host, sub_app.world_mut());
    sub_app.init_resource::<EntityIdCounter>();
    if host.contains_resource::<ColumnTraceSender>() {
        sub_app.init_resource::<ColumnTraceLog>();
    }
    copy_host_resources(host, &mut sub_app);
    sub_app.insert_resource(WorldSeed(facts.recipe.seed.cast_unsigned()));
    if let Some(entropy) = host.get_resource::<LevelEntropy>() {
        sub_app.insert_resource(entropy.level_random(facts.dimension.as_str()));
    }
    sub_app
}

pub(crate) async fn build_dimension(parts: DimensionParts) -> Result<SubApp, DimSpawnError> {
    let DimensionParts {
        facts,
        mut sub_app,
        roots,
        layering,
        rules,
        seed,
        builders,
        plugins,
        first_writes,
    } = parts;
    add_engine_parts(&mut sub_app, &roots, &layering, rules);
    builders.build(&seed, &facts.build(), &mut sub_app)?;
    if let Some(generator) = &facts.generator {
        (generator.plan)(&facts.recipe.generator, &facts.build(), sub_app.world_mut())?;
    }
    plugins.build(&facts.dimension, &mut sub_app);
    spawn_dimension_entity(&mut sub_app, &facts);
    plugins_ready(&mut sub_app, &facts.dimension).await;
    sub_app.finish();
    sub_app.cleanup();
    run_schedules_on_one_thread(sub_app.world_mut());
    first_writes.write().await?;
    Ok(sub_app)
}

fn add_engine_parts(
    sub_app: &mut SubApp,
    roots: &PackRoots,
    layering: &PackLayering,
    rules: DimensionBlockRules,
) {
    sub_app.init_resource::<DimInbox>();
    register_cell_messages(sub_app);
    sub_app.init_resource::<mcrs_minecraft_engine_session::DimPlayerIndex>();
    add_inbox_systems(sub_app);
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
    rules.add_to(sub_app);
    sub_app.add_plugins((BlockBreakPlugin, DimPlayerPlugin));
    sub_app.add_plugins(DimHeightmapPlugin);
    sub_app.add_plugins(ColumnStorePlugin::<ColumnStreams>::default());
}

fn spawn_dimension_entity(sub_app: &mut SubApp, facts: &DimensionFacts) {
    let mut dimension = sub_app.world_mut().spawn((
        DimensionBundle::new(facts.dimension.clone(), facts.type_config),
        DimensionTypeId(facts.recipe.dimension_type),
    ));
    if facts.has_sky {
        dimension.insert(HasSkyLight);
    }
    if facts.has_weather {
        dimension.insert(HasWeather);
    }
}

async fn plugins_ready(sub_app: &mut SubApp, dimension: &ResourceKeyBuf<Dimension>) {
    let waiting = std::time::Instant::now();
    let mut warned = false;
    while sub_app.plugins_state() == PluginsState::Adding {
        bevy_tasks::futures_lite::future::yield_now().await;
        if !warned && waiting.elapsed() > std::time::Duration::from_secs(10) {
            warn!(
                %dimension,
                "a plugin of this dimension is not ready after 10 s; the dimension opens when it is"
            );
            warned = true;
        }
    }
}

fn register_cell_messages(sub_app: &mut SubApp) {
    sub_app.add_message::<OutboundPlayerPacket>();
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
    sub_app.init_resource::<DimensionOrders>();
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
pub(crate) struct UnknownDimensionType {
    pub(crate) dimension: String,
    pub(crate) dimension_type: u16,
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub(crate) enum DimSpawnError {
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
    #[error(transparent)]
    NotInSeed(#[from] NotInSeed),
    #[error("no plugin adds the generator type {}", .0.location())]
    NoGeneratorType(ChunkGenerator),
    #[error(transparent)]
    Generator(#[from] GeneratorFailure),
    #[error(transparent)]
    Save(#[from] SaveError),
}

impl From<DimSpawnError> for DimensionError {
    fn from(error: DimSpawnError) -> Self {
        match error {
            DimSpawnError::NoGeneratorType(generator) => Self::NoGeneratorType(generator),
            DimSpawnError::Generator(error) => Self::Generator(error),
            DimSpawnError::Save(error) => Self::Save(error),
            DimSpawnError::DimensionOutsideSave => Self::OutsideSave,
            error => Self::NotBuilt(error.to_string()),
        }
    }
}

fn copy_host_resources(host: &World, sub_app: &mut SubApp) {
    sub_app.insert_resource(
        host.get_resource::<BlockSimulationConfig>()
            .copied()
            .unwrap_or_default(),
    );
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
    if let Some(list) = host.get_resource::<DimensionList>() {
        sub_app.insert_resource(list.clone());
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
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChunkRecordCompression(pub RecordCompression);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SynchronousChunkWrites(pub SynchronousWrites);

struct ColumnDir {
    dir: PathBuf,
    writes: bool,
}

fn column_dir(
    world: &World,
    request: &DimSpawnRequest,
) -> Result<Option<ColumnDir>, DimSpawnError> {
    let (dir, writes) = match &request.storage {
        DimensionStorage::Memory => return Ok(None),
        DimensionStorage::Folder(folder) => (folder.join("region"), true),
        DimensionStorage::ReadOnly(folder) => (folder.join("region"), false),
        DimensionStorage::World => {
            let Some(source) = world.get_resource::<WorldSource>() else {
                return Ok(None);
            };
            let save = world.get_resource::<WorldSave>();
            if save.is_some_and(|save| save.0 != source.0) {
                return Err(DimSpawnError::TwoFolders);
            }
            let dir = region_dir(&source.0, &request.dimension)
                .ok_or(DimSpawnError::DimensionOutsideSave)?;
            (dir, save.is_some())
        }
    };
    Ok(Some(ColumnDir { dir, writes }))
}

fn column_disk(
    world: &World,
    request: &DimSpawnRequest,
    layout: ColumnLayout,
) -> Result<Backing<RegionDisk>, DimSpawnError> {
    let Some(ColumnDir { dir, writes }) = column_dir(world, request)? else {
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
                dimension_type: request.recipe.dimension_type.number(),
            })?;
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
    if !writes {
        return Ok(Backing::ReadOnly(disk));
    }
    let quarantine = world
        .get_resource::<WorldSave>()
        .and_then(|save| quarantine_dir(&save.0, &request.dimension));
    if let Some(quarantine) = quarantine {
        disk = disk.with_quarantine(quarantine);
    }
    Ok(Backing::ReadWrite(disk))
}
