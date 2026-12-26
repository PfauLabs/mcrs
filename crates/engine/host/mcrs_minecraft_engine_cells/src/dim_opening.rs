use std::mem;
use std::pin::pin;
use std::time::{Duration, Instant};

use bevy_app::SubApp;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{Mut, World};
use bevy_platform::cell::SyncCell;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{AsyncComputeTaskPool, IoTaskPool, Task};
use mcrs_engine_cell::Tick;
use mcrs_engine_store::Backing;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_channel::DimOpened;
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_dimension::{
    DimensionLabel, DimensionList, DimensionTypeId, RunningDimension, RunningDimensions, WorldSave,
    find_world_spawn,
};
use mcrs_minecraft_engine_dimensions::{
    DimSpawnMode, DimSpawnRequest, DimensionError, FirstStart, SavedStartList, WorldFiles,
};
use mcrs_minecraft_engine_shared::{SavedSpawn, Weather};
use mcrs_minecraft_engine_world::{
    DimensionBuilders, DimensionHostBuilder, StageHosts, WorldPlacement,
};
use mcrs_minecraft_region_disk::RegionDisk;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::SaveError;
use tracing::{error, warn};

use crate::dim::DimSubAppHandle;
use crate::dim_cells::DimCells;
use crate::sub_app_builder::{
    CollectedDimension, DimSpawnError, DimensionFacts, FirstWrites, build_dimension,
    collect_dimension, world_placement,
};

const OPENING_BUDGET: Duration = Duration::from_millis(2);

#[derive(Resource, Default)]
pub(crate) struct Openings {
    waiting: Vec<AskedOpening>,
    building: Vec<Opening>,
    held: Vec<HeldDimension>,
    ended: Vec<EndedOpening>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpeningCause {
    Start,
    Order,
}

pub(crate) struct AskedOpening {
    pub(crate) cause: OpeningCause,
    pub(crate) request: DimSpawnRequest,
    pub(crate) first_writes: FirstWrites,
}

pub(crate) struct EndedOpening {
    pub(crate) cause: OpeningCause,
    pub(crate) dimension: ResourceKeyBuf<Dimension>,
    pub(crate) result: Result<Entity, DimensionError>,
}

struct HeldDimension {
    landing: Landing,
    sub_app: SyncCell<SubApp>,
}

struct Opening {
    mode: DimSpawnMode,
    landing: Landing,
    build: Task<Result<SubApp, DimSpawnError>>,
}

struct Landing {
    cause: OpeningCause,
    facts: DimensionFacts,
    disk: Backing<RegionDisk>,
    unsent_from: Tick,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GenerationClaim;

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("the dimension {dimension} does not open: {error}")]
    Dimension {
        dimension: ResourceKeyBuf<Dimension>,
        #[source]
        error: DimensionError,
    },
    #[error(transparent)]
    Save(#[from] SaveError),
}

#[derive(Resource, Default)]
pub(crate) struct StartFailures(Vec<(ResourceKeyBuf<Dimension>, DimensionError)>);

impl StartFailures {
    pub(crate) fn add(&mut self, dimension: ResourceKeyBuf<Dimension>, error: DimensionError) {
        self.0.push((dimension, error));
    }

    pub(crate) fn check(host: &mut World) -> Result<(), StartError> {
        let Some(mut failures) = host.get_resource_mut::<Self>() else {
            return Ok(());
        };
        let failures = mem::take(&mut failures.0);
        if failures.is_empty() {
            return Ok(());
        }
        let spawn = listed_world_spawn(host);
        let first_start = host.contains_resource::<FirstStart>();
        let mut stops = None;
        for (dimension, error) in failures {
            if stops.is_none() && (first_start || spawn.as_ref() == Some(&dimension)) {
                stops = Some(StartError::Dimension { dimension, error });
            } else {
                error!(%dimension, %error, "a dimension stays closed");
            }
        }
        stops.map_or(Ok(()), Err)
    }
}

fn listed_world_spawn(host: &World) -> Option<ResourceKeyBuf<Dimension>> {
    let list = host.get_resource::<DimensionList>()?;
    let saved_list = host.get_resource::<SavedStartList>();
    let saved = host.get_resource::<SavedSpawn>();
    find_world_spawn(saved.map(|saved| &saved.0.dimension), Some(list), |key| {
        let listed = list.index_of(key).is_some()
            || saved_list.is_some_and(|saved| saved.0.contains_key(key));
        listed.then(|| key.clone())
    })
}

impl Openings {
    pub(crate) fn cancel(&mut self, dimension: &ResourceKeyBuf<Dimension>) -> bool {
        let before = self.unfinished();
        self.waiting
            .retain(|asked| asked.request.dimension != *dimension);
        self.building
            .retain(|opening| opening.landing.facts.dimension != *dimension);
        self.held
            .retain(|held| held.landing.facts.dimension != *dimension);
        let cancelled = self.unfinished() < before;
        if cancelled {
            self.end(
                OpeningCause::Order,
                dimension.clone(),
                Err(DimensionError::ClosedWhileOpening),
            );
        }
        cancelled
    }

    fn unfinished(&self) -> usize {
        self.waiting.len() + self.building.len() + self.held.len()
    }

    pub(crate) fn opens(&self, dimension: &ResourceKeyBuf<Dimension>) -> bool {
        self.waiting
            .iter()
            .any(|asked| asked.request.dimension == *dimension)
            || self
                .building
                .iter()
                .any(|opening| opening.landing.facts.dimension == *dimension)
            || self
                .held
                .iter()
                .any(|held| held.landing.facts.dimension == *dimension)
    }

    pub(crate) fn ask(&mut self, asked: AskedOpening) {
        self.waiting.push(asked);
    }

    pub(crate) fn any_ended(&self) -> bool {
        !self.ended.is_empty()
    }

    pub(crate) fn take_ended(&mut self) -> Vec<EndedOpening> {
        mem::take(&mut self.ended)
    }

    fn end(
        &mut self,
        cause: OpeningCause,
        dimension: ResourceKeyBuf<Dimension>,
        result: Result<Entity, DimensionError>,
    ) {
        self.ended.push(EndedOpening {
            cause,
            dimension,
            result,
        });
    }

    pub(crate) fn advance(&mut self, host: &mut World, requests: Vec<DimSpawnRequest>) {
        self.admit(host, requests);
        let started = Instant::now();
        self.land_finished(host, started);
        self.start(host, started);
        self.land_awaited(host);
    }

    pub(crate) fn finish_first_start(&mut self, host: &mut World) -> Result<(), StartError> {
        if !self.waiting.is_empty() || !self.building.is_empty() || self.any_failed() {
            return Ok(());
        }
        for HeldDimension { landing, sub_app } in mem::take(&mut self.held) {
            self.land(host, landing, SyncCell::to_inner(sub_app));
        }
        if self.any_failed() {
            return Ok(());
        }
        match host.remove_resource::<FirstStart>() {
            Some(FirstStart(files)) => write_first_files(host, files),
            None => Ok(()),
        }
    }

    fn any_failed(&self) -> bool {
        self.ended.iter().any(|ended| ended.result.is_err())
    }

    fn admit(&mut self, host: &World, requests: Vec<DimSpawnRequest>) {
        let running = host.get_resource::<RunningDimensions>();
        for request in requests {
            let runs = running
                .is_some_and(|running| running.iter().any(|open| open.key == request.dimension));
            if runs || self.opens(&request.dimension) {
                warn!(
                    dimension = %request.dimension,
                    "the dimension is open or opens now; the request to open it is dropped"
                );
                continue;
            }
            self.ask(AskedOpening {
                cause: OpeningCause::Start,
                request,
                first_writes: FirstWrites::default(),
            });
        }
    }

    fn start(&mut self, host: &mut World, started: Instant) {
        let pool = dimension_pool(host);
        for (index, asked) in mem::take(&mut self.waiting).into_iter().enumerate() {
            let can_wait = pool.is_some() && asked.request.mode == DimSpawnMode::Background;
            if can_wait && index > 0 && started.elapsed() >= OPENING_BUDGET {
                self.waiting.push(asked);
                continue;
            }
            let AskedOpening {
                cause,
                request,
                first_writes,
            } = asked;
            let unsent_from = host
                .get_resource::<DimCells>()
                .map_or_else(Tick::default, DimCells::next_tick);
            let collected = collect_dimension(host, &request, first_writes);
            let CollectedDimension { facts, disk, parts } = match collected {
                Ok(collected) => collected,
                Err(error) => {
                    self.end(cause, request.dimension, Err(error.into()));
                    continue;
                }
            };
            let landing = Landing {
                cause,
                facts,
                disk,
                unsent_from,
            };
            match pool {
                Some(pool) => self.building.push(Opening {
                    mode: request.mode,
                    landing,
                    build: pool.spawn(build_dimension(parts)),
                }),
                None => self.receive(host, landing, wait_for(build_dimension(parts))),
            }
        }
    }

    fn land_finished(&mut self, host: &mut World, started: Instant) {
        let mut landed = false;
        for mut opening in mem::take(&mut self.building) {
            if landed && started.elapsed() >= OPENING_BUDGET {
                self.building.push(opening);
                continue;
            }
            match check_ready(&mut opening.build) {
                Some(built) => {
                    self.receive(host, opening.landing, built);
                    landed = true;
                }
                None => self.building.push(opening),
            }
        }
    }

    fn land_awaited(&mut self, host: &mut World) {
        for opening in mem::take(&mut self.building) {
            match opening.mode {
                DimSpawnMode::BeforeNextTick => {
                    self.receive(host, opening.landing, wait_for(opening.build));
                }
                DimSpawnMode::Background => self.building.push(opening),
            }
        }
    }

    fn receive(
        &mut self,
        host: &mut World,
        landing: Landing,
        built: Result<SubApp, DimSpawnError>,
    ) {
        match built {
            Ok(sub_app) if host.contains_resource::<FirstStart>() => {
                self.held.push(HeldDimension {
                    landing,
                    sub_app: SyncCell::new(sub_app),
                });
            }
            Ok(sub_app) => self.land(host, landing, sub_app),
            Err(error) => self.end(landing.cause, landing.facts.dimension, Err(error.into())),
        }
    }

    fn land(&mut self, host: &mut World, landing: Landing, sub_app: SubApp) {
        let cause = landing.cause;
        let dimension = landing.facts.dimension.clone();
        let landed = landing.land(host, sub_app);
        self.end(cause, dimension, landed.map_err(DimensionError::from));
    }
}

pub(crate) fn dimension_pool(host: &World) -> Option<&'static AsyncComputeTaskPool> {
    AsyncComputeTaskPool::try_get().filter(|_| world_placement(host) != WorldPlacement::Inline)
}

fn write_first_files(host: &World, files: WorldFiles) -> Result<(), StartError> {
    let (Some(save), Some(registries)) = (
        host.get_resource::<WorldSave>().cloned(),
        host.get_resource::<CurrentRegistries>(),
    ) else {
        return Ok(());
    };
    let registries = (**registries).clone();
    wait_for(IoTaskPool::get().spawn(async move { files.write(&save, &registries) }))?;
    Ok(())
}

fn wait_for<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    loop {
        if let Some(done) = check_ready(&mut work) {
            return done;
        }
        bevy_tasks::tick_global_task_pools_on_main_thread();
        std::thread::yield_now();
    }
}

impl Landing {
    fn land(self, host: &mut World, mut sub_app: SubApp) -> Result<Entity, DimSpawnError> {
        let Self {
            facts,
            disk,
            unsent_from,
            ..
        } = self;
        let label = host
            .spawn((
                facts.dimension.clone(),
                DimensionTypeId(facts.recipe.dimension_type),
                facts.recipe.clone(),
                facts.autosave,
                facts.storage.clone(),
            ))
            .id();
        sub_app.insert_resource(DimensionLabel(label));
        let hosts: Vec<DimensionHostBuilder> = host
            .get_resource::<DimensionBuilders>()
            .map(|builders| builders.hosts().to_vec())
            .unwrap_or_default();
        for builder in hosts {
            builder(host, label, &facts.build(), sub_app.world());
        }
        if let Some(generator) = &facts.generator
            && let Err(error) = (generator.attach)(host, label, sub_app.world_mut())
        {
            host.despawn(label);
            return Err(error.into());
        }
        publish_dimension(host, &facts, label);
        copy_landing_state(host, &mut sub_app);
        if host.get::<GenerationClaim>(label).is_some()
            && let Some(mut store) = sub_app.world_mut().get_resource_mut::<ColumnStoreLink>()
        {
            store.generate_through_world();
        }
        host.init_resource::<DimCells>();
        host.resource_scope(|host, mut cells: Mut<DimCells>| {
            let hosts = StageHosts::of(host);
            cells.add(
                label,
                sub_app,
                unsent_from,
                facts.layout,
                hosts.cells,
                hosts.stores,
            );
            cells.set_disk(label, disk, hosts.stores);
        });
        Ok(label)
    }
}

fn publish_dimension(host: &mut World, facts: &DimensionFacts, label: Entity) {
    host.entity_mut(label).insert(DimSubAppHandle);
    host.write_message(DimOpened { dim: label });
    let first_weather_dimension = facts.has_weather
        && !host
            .get_resource::<RunningDimensions>()
            .is_some_and(|running| running.iter().any(|dimension| dimension.has_weather));
    if first_weather_dimension && let Some(mut weather) = host.get_resource_mut::<Weather>() {
        let level = weather.initial_level();
        weather.set_if_neq(Weather { level, ..*weather });
    }
    host.get_resource_or_init::<RunningDimensions>()
        .insert(RunningDimension {
            label,
            key: facts.dimension.clone(),
            dimension_type: facts.recipe.dimension_type,
            has_weather: facts.has_weather,
        });
}

fn copy_landing_state(host: &World, sub_app: &mut SubApp) {
    sub_app.insert_resource(host.get_resource::<Weather>().copied().unwrap_or_default());
    sub_app.insert_resource(
        host.get_resource::<RunningDimensions>()
            .cloned()
            .unwrap_or_default(),
    );
}
