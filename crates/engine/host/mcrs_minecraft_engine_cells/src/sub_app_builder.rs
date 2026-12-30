use std::path::PathBuf;

use bevy_app::{FixedPreUpdate, FixedUpdate, Last, PluginsState, PostUpdate, SubApp};
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_engine_store::Backing;
use tracing::warn;

use crate::dim_tick::{DimInbox, drain_dim_inbox, evict_players, inbox_holds_messages};
use crate::dimension_door::WorldSpawn;
use crate::folder_claims::FolderAccess;
use crate::own_players::{OwnPlayers, report_own_players};
use crate::resolve_dimension::NewDimensionFile;
use crate::start_list::StartListUpdate;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::DimensionEnvironment;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_block::{BlockRequestPlugin, DimensionBlockRules};
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_channel::{
    CommandHandoff, DimMail, ForeignPlayers, JoinPrepared, ShutdownRequest, SpawnChosen,
};
use mcrs_minecraft_engine_column_lifecycle::{ColumnTraceLog, ColumnTraceSender};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_columns::{
    BlockHeightmapPredicates, ColumnStorePlugin, DimHeightmapPlugin,
};
use mcrs_minecraft_engine_dimension::{
    DimensionPlugins, DimensionTypeConfig, DimensionTypeId, EntityIdCounter, HasSkyLight,
    HasWeather, LevelEntropy, SeaLevel, SearchTop, WorldSave, WorldSource,
};
use mcrs_minecraft_engine_dimensions::{
    DimensionError, DimensionOrders, DimensionStorage, GeneratorType, GeneratorTypes,
};
use mcrs_minecraft_engine_player::DimPlayerPlugin;
use mcrs_minecraft_engine_player::PlayerTrackerPlugin;
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_section::ColumnLifecycleSet;
use mcrs_minecraft_engine_shared::{DimInboxDrain, InboundPlayerSpawn};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::{
    DimensionBuild, DimensionBuilders, DimensionBundle, DimensionPlugin, DimensionSeed,
    WorldPlacement, run_schedules_on_one_thread,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random_tick::RandomTickTable;
use mcrs_minecraft_region_disk::{RegionDisk, quarantine_dir, region_dir};
use mcrs_minecraft_region_file::{RecordCompression, SynchronousWrites};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_save::{Autosave, SaveError};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;

#[derive(Debug, Clone)]
pub(crate) struct DimSpawnRequest {
    pub(crate) dimension: ResourceKeyBuf<Dimension>,
    pub(crate) recipe: DimensionRecipe,
    pub(crate) storage: DimensionStorage,
    pub(crate) autosave: Autosave,
}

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
    pub(crate) has_fast_lava: bool,
    pub(crate) has_ceiling: bool,
    pub(crate) generator: GeneratorType,
}

impl DimensionFacts {
    fn read(host: &World, request: &DimSpawnRequest) -> Result<Self, DimensionError> {
        let dimension_type = request.recipe.dimension_type;
        let file = host
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| registries.registry::<DimensionTypeFile>())
            .and_then(|types| types.get(Id::checked(dimension_type.number(), types.len())?))
            .ok_or_else(|| unknown_dimension_type(request))?;
        let (dimension_type, environment) = file.split();
        let environment =
            DimensionEnvironment::of(&request.dimension, &dimension_type, &environment);
        let type_config = DimensionTypeConfig::of(file);
        Ok(Self {
            dimension: request.dimension.clone(),
            recipe: request.recipe.clone(),
            autosave: request.autosave,
            storage: request.storage.clone(),
            type_config,
            layout: type_config
                .layout()
                .ok_or_else(|| not_built("the dimension type gives no column extent"))?,
            has_sky: dimension_type.has_skylight,
            has_weather: environment.can_have_weather,
            has_fast_lava: environment.has_fast_lava(),
            has_ceiling: dimension_type.has_ceiling,
            generator: generator_row(host, &request.recipe.generator)?,
        })
    }

    pub(crate) fn build(&self) -> DimensionBuild<'_> {
        DimensionBuild {
            dimension: &self.dimension,
            type_config: self.type_config,
            has_sky_light: self.has_sky,
            has_fast_lava: self.has_fast_lava,
        }
    }
}

fn generator_row(
    host: &World,
    generator: &ChunkGenerator,
) -> Result<GeneratorType, DimensionError> {
    host.get_resource::<GeneratorTypes>()
        .and_then(|types| types.get(generator.location()))
        .ok_or_else(|| DimensionError::NoGeneratorType(generator.clone()))
}

pub(crate) struct CollectedDimension {
    pub(crate) facts: DimensionFacts,
    pub(crate) disk: Backing<RegionDisk>,
    pub(crate) parts: DimensionParts,
}

pub(crate) struct DimensionParts {
    facts: DimensionFacts,
    sub_app: SubApp,
    rules: Option<DimensionBlockRules>,
    seed: DimensionSeed,
    builders: DimensionBuilders,
    plugins: DimensionPlugins,
    executor: DimensionExecutor,
}

#[derive(Default)]
pub(crate) struct FirstWrites {
    pub(crate) dimension: Option<NewDimensionFile>,
    pub(crate) start_list: Option<StartListUpdate>,
}

impl FirstWrites {
    pub(crate) fn is_empty(&self) -> bool {
        self.dimension.is_none() && self.start_list.is_none()
    }

    pub(crate) async fn write(self) -> Result<(), SaveError> {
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
) -> Result<CollectedDimension, DimensionError> {
    let facts = DimensionFacts::read(host, request)?;
    let rules = host.get_resource::<DimensionBlockRules>().copied();
    if rules.is_some() && !host.contains_resource::<Baked<RandomTickTable>>() {
        return Err(not_built(
            "the block tables are not baked; finish and clean up the app before a dimension opens",
        ));
    }
    let columns = column_dir(host, request)?;
    let disk = column_disk(host, request, facts.layout, columns)?;
    let sub_app = start_sub_app(host, &facts);
    let builders = host
        .get_resource::<DimensionBuilders>()
        .cloned()
        .unwrap_or_default();
    let parts = DimensionParts {
        facts: facts.clone(),
        sub_app,
        rules,
        seed: builders.collect(host),
        builders,
        plugins: host
            .get_resource::<DimensionPlugins>()
            .cloned()
            .unwrap_or_default(),
        executor: host
            .get_resource::<DimensionExecutor>()
            .copied()
            .unwrap_or_default(),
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

pub(crate) async fn build_dimension(parts: DimensionParts) -> Result<SubApp, DimensionError> {
    let DimensionParts {
        facts,
        mut sub_app,
        rules,
        seed,
        builders,
        plugins,
        executor,
    } = parts;
    add_engine_parts(&mut sub_app, rules);
    builders
        .build(&seed, &facts.build(), &mut sub_app)
        .map_err(not_built)?;
    (facts.generator.plan)(&facts.recipe, &facts.build(), sub_app.world_mut())?;
    plugins.build(&facts.dimension, &mut sub_app);
    let top = if facts.has_ceiling {
        SearchTop::Height((facts.generator.spawn)(&facts.recipe, sub_app.world()).height)
    } else {
        SearchTop::Heightmap
    };
    let sea_level = SeaLevel((facts.generator.sea_level)(&facts.recipe, sub_app.world()));
    spawn_dimension_entity(&mut sub_app, &facts, top, sea_level);
    plugins_ready(&mut sub_app, &facts.dimension).await;
    sub_app.finish();
    sub_app.cleanup();
    if executor == DimensionExecutor::Single {
        run_schedules_on_one_thread(sub_app.world_mut());
    }
    Ok(sub_app)
}

fn add_engine_parts(sub_app: &mut SubApp, rules: Option<DimensionBlockRules>) {
    sub_app.init_resource::<DimInbox>();
    register_cell_messages(sub_app);
    sub_app.init_resource::<mcrs_minecraft_engine_session::DimPlayerIndex>();
    add_inbox_systems(sub_app);
    sub_app.add_plugins(DimensionPlugin);
    sub_app.init_resource::<bevy_ecs::reflect::AppTypeRegistry>();
    sub_app.add_plugins(PlayerTrackerPlugin);
    if let Some(rules) = rules {
        rules.add_to(sub_app);
    }
    sub_app.add_plugins((BlockRequestPlugin, DimPlayerPlugin));
    sub_app.add_systems(
        PostUpdate,
        evict_players.run_if(resource_exists::<WorldSpawn>),
    );
    sub_app.add_plugins(DimHeightmapPlugin);
    sub_app.add_plugins(ColumnStorePlugin::<ColumnStreams>::default());
}

fn spawn_dimension_entity(
    sub_app: &mut SubApp,
    facts: &DimensionFacts,
    top: SearchTop,
    sea_level: SeaLevel,
) {
    let mut dimension = sub_app.world_mut().spawn((
        DimensionBundle::new(facts.dimension.clone(), facts.type_config),
        DimensionTypeId(facts.recipe.dimension_type),
        top,
        sea_level,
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
    sub_app.init_resource::<Messages<OutboundPlayerPacket>>();
    sub_app.add_message::<JoinPrepared>();
    sub_app.add_message::<SpawnChosen>();
    sub_app.add_message::<InboundPlayerSpawn>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::InboundPlayerDespawn>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::OutboundPlayerLeft>();
    sub_app.add_message::<mcrs_minecraft_engine_shared::OutboundPlayerReleased>();
    sub_app.init_resource::<mcrs_minecraft_engine_shared::InboundPackets>();
    sub_app.init_resource::<mcrs_minecraft_engine_packet_events::UnobservedPackets>();
    sub_app.init_resource::<Messages<mcrs_minecraft_engine_tab_list::OutboundTabPlayer>>();
    sub_app.add_message::<mcrs_minecraft_engine_player_flow::PlayerTransfer>();
    sub_app.add_message::<OrderedPlayer>();
    sub_app.add_message::<CommandHandoff>();
    sub_app.add_message::<ShutdownRequest>();
    sub_app.init_resource::<DimMail>();
    sub_app.init_resource::<DimensionOrders>();
    sub_app.init_resource::<ForeignPlayers>();
    sub_app.init_resource::<OwnPlayers>();
    sub_app.add_systems(Last, report_own_players);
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

fn heightmaps_pending(
    pending: Res<mcrs_minecraft_engine_columns::PendingColumnHeightmaps>,
) -> bool {
    !pending.0.is_empty()
}

fn not_built(reason: impl ToString) -> DimensionError {
    DimensionError::NotBuilt(reason.to_string())
}

fn unknown_dimension_type(request: &DimSpawnRequest) -> DimensionError {
    not_built(format_args!(
        "dimension {} names dimension type {}, which the loaded registry does not hold",
        request.dimension.as_str(),
        request.recipe.dimension_type.number()
    ))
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
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChunkRecordCompression(pub RecordCompression);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SynchronousChunkWrites(pub SynchronousWrites);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DimensionExecutor {
    #[default]
    Single,
    Multi,
}

fn column_dir(world: &World, request: &DimSpawnRequest) -> Result<Option<PathBuf>, DimensionError> {
    let dir = match &request.storage {
        DimensionStorage::Memory => return Ok(None),
        DimensionStorage::Folder(folder) | DimensionStorage::ReadOnly(folder) => {
            folder.join("region")
        }
        DimensionStorage::World => {
            let Some(source) = world.get_resource::<WorldSource>() else {
                return Ok(None);
            };
            let save = world.get_resource::<WorldSave>();
            if save.is_some_and(|save| save.0 != source.0) {
                return Err(not_built(
                    "the world is read from one folder and written to another",
                ));
            }
            region_dir(&source.0, &request.dimension).ok_or(DimensionError::OutsideSave)?
        }
    };
    Ok(Some(dir))
}

fn column_disk(
    world: &World,
    request: &DimSpawnRequest,
    layout: ColumnLayout,
    dir: Option<PathBuf>,
) -> Result<Backing<RegionDisk>, DimensionError> {
    let Some(dir) = dir else {
        return Ok(Backing::None);
    };
    let blocks = world
        .get_resource::<Blocks>()
        .ok_or_else(|| not_built("the world has a save but no block table for its region files"))?;
    let registries = world
        .get_resource::<CurrentRegistries>()
        .ok_or_else(|| unknown_dimension_type(request))?;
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
    if !FolderAccess::of(world.get_resource::<WorldSave>()).writes(&request.storage) {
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
