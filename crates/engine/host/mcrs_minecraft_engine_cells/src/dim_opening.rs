use std::mem;
use std::pin::pin;
use std::time::{Duration, Instant};

use bevy_app::{App, AppExit, SubApp};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{Mut, World};
use bevy_tasks::futures::check_ready;
use bevy_tasks::{AsyncComputeTaskPool, Task};
use mcrs_engine_cell::Tick;
use mcrs_engine_store::Backing;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_channel::DimOpened;
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_dimension::{
    DimensionLabel, DimensionList, DimensionTypeId, RunningDimension, RunningDimensions,
};
use mcrs_minecraft_engine_dimensions::{
    DimSpawnMode, DimSpawnQueue, DimSpawnRequest, DimensionError,
};
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_engine_world::{
    DimensionBuilders, DimensionHostBuilder, StageHosts, WorldPlacement,
};
use mcrs_minecraft_region_disk::RegionDisk;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_worldgen_key::biome_keys::THE_VOID;
use mcrs_minecraft_worldgen_key::registry_keys::BIOME;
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
    ended: Vec<EndedOpening>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpeningCause {
    Queue,
    Order,
}

pub(crate) struct AskedOpening {
    pub(crate) cause: OpeningCause,
    pub(crate) request: DimSpawnRequest,
    pub(crate) first_writes: FirstWrites,
}

pub(crate) struct EndedOpening {
    pub(crate) dimension: ResourceKeyBuf<Dimension>,
    pub(crate) result: Result<Entity, DimensionError>,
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

pub fn drain_dim_spawn_queue(app: &mut App) {
    let host = app.world_mut();
    let Some(mut queue) = host.get_resource_mut::<DimSpawnQueue>() else {
        return;
    };
    let requests = mem::take(&mut queue.0);
    let mut openings = mem::take(&mut *host.get_resource_or_init::<Openings>());
    if host
        .get_resource::<DimCells>()
        .is_some_and(DimCells::saves_last)
    {
        return;
    }
    openings.admit(host, requests);
    let started = Instant::now();
    openings.land_finished(host, started);
    openings.start(host, started);
    openings.land_awaited(host);
    host.insert_resource(openings);
}

impl Openings {
    pub(crate) fn cancel(&mut self, dimension: &ResourceKeyBuf<Dimension>) -> bool {
        let before = self.waiting.len() + self.building.len();
        self.waiting
            .retain(|asked| asked.request.dimension != *dimension);
        self.building
            .retain(|opening| opening.landing.facts.dimension != *dimension);
        let cancelled = self.waiting.len() + self.building.len() < before;
        if cancelled {
            self.end(dimension.clone(), Err(DimSpawnError::Closed));
        }
        cancelled
    }

    pub(crate) fn opens(&self, dimension: &ResourceKeyBuf<Dimension>) -> bool {
        self.waiting
            .iter()
            .any(|asked| asked.request.dimension == *dimension)
            || self
                .building
                .iter()
                .any(|opening| opening.landing.facts.dimension == *dimension)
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

    fn end(&mut self, dimension: ResourceKeyBuf<Dimension>, result: Result<Entity, DimSpawnError>) {
        self.ended.push(EndedOpening {
            dimension,
            result: result.map_err(DimensionError::from),
        });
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
                cause: OpeningCause::Queue,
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
                    report_failure(cause, &request.dimension, &error);
                    self.end(request.dimension, Err(error));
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
                None => self.land(host, landing, wait_for(build_dimension(parts))),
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
                    self.land(host, opening.landing, built);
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
                    self.land(host, opening.landing, wait_for(opening.build));
                }
                DimSpawnMode::Background => self.building.push(opening),
            }
        }
    }

    fn land(&mut self, host: &mut World, landing: Landing, built: Result<SubApp, DimSpawnError>) {
        let cause = landing.cause;
        let dimension = landing.facts.dimension.clone();
        let landed = built.and_then(|sub_app| landing.land(host, sub_app));
        if let Err(error) = &landed {
            report_failure(cause, &dimension, error);
            if cause == OpeningCause::Queue {
                stop_a_failed_start(host, &dimension);
            }
        }
        self.end(dimension, landed);
    }
}

pub(crate) fn dimension_pool(host: &World) -> Option<&'static AsyncComputeTaskPool> {
    AsyncComputeTaskPool::try_get().filter(|_| world_placement(host) != WorldPlacement::Inline)
}

fn wait_for(
    build: impl Future<Output = Result<SubApp, DimSpawnError>>,
) -> Result<SubApp, DimSpawnError> {
    let mut build = pin!(build);
    loop {
        if let Some(built) = check_ready(&mut build) {
            return built;
        }
        bevy_tasks::tick_global_task_pools_on_main_thread();
        std::thread::yield_now();
    }
}

fn report_failure(
    cause: OpeningCause,
    dimension: &ResourceKeyBuf<Dimension>,
    error: &DimSpawnError,
) {
    if cause == OpeningCause::Queue {
        error!(%dimension, %error, "a dimension was not spawned");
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
        switch_generation(host, &facts, label, &mut sub_app);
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

fn stop_a_failed_start(host: &mut World, dimension: &ResourceKeyBuf<Dimension>) {
    let in_start_list = host
        .get_resource::<DimensionList>()
        .is_some_and(|list| list.index_of(dimension).is_some());
    if in_start_list {
        host.write_message(AppExit::error());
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

fn switch_generation(host: &World, facts: &DimensionFacts, label: Entity, sub_app: &mut SubApp) {
    let Some(mut store) = sub_app.world_mut().get_resource_mut::<ColumnStoreLink>() else {
        return;
    };
    if host.get::<GenerationClaim>(label).is_some() {
        store.generate_through_world();
        return;
    }
    let dimension = facts.dimension.as_str();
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
    store.fill_missing_with_air(facts.layout, biome.unwrap_or_default());
}
