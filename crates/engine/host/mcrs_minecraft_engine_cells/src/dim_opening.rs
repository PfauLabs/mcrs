use std::mem;
use std::path::PathBuf;
use std::pin::pin;
use std::time::Duration;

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
use mcrs_engine_store::{Backing, SharedStore};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_channel::DimOpened;
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_dimension::{
    DimensionLabel, DimensionTypeId, RunningDimension, RunningDimensions, WorldSave,
};
use mcrs_minecraft_engine_dimensions::{DimensionError, FirstStart, StartList, WorldFiles};
use mcrs_minecraft_engine_shared::{SavedSpawn, Weather};
use mcrs_minecraft_engine_world::{StageHosts, WorldPlacement};
use mcrs_minecraft_region_disk::RegionDisk;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::SaveError;
use tracing::error;

use crate::dim::DimSubAppHandle;
use crate::dim_cells::{Dim, DimCells};
use crate::sub_app_builder::{
    CollectedDimension, DimSpawnError, DimSpawnRequest, DimensionFacts, FirstWrites,
    build_dimension, collect_dimension, world_placement,
};

pub(crate) const OPENING_BUDGET: Duration = Duration::from_millis(2);

pub(crate) enum Opening {
    Asked(Box<AskedOpening>),
    Building(Box<Landing>, Task<Result<SubApp, DimSpawnError>>),
    Built(Box<Landing>, Box<SyncCell<SubApp>>),
}

pub(crate) enum OpeningProgress {
    Opening(Opening),
    Ended(Result<Entity, DimensionError>),
}

pub(crate) struct AskedOpening {
    pub(crate) request: DimSpawnRequest,
    pub(crate) first_writes: FirstWrites,
}

pub(crate) struct Landing {
    facts: DimensionFacts,
    columns: Option<PathBuf>,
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
        let spawn = listed_world_spawn(host).cloned();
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

fn listed_world_spawn(host: &World) -> Option<&ResourceKeyBuf<Dimension>> {
    let saved = host.get_resource::<SavedSpawn>();
    host.get_resource::<StartList>()?
        .world_spawn(saved.map(|saved| &saved.0.dimension))
}

impl Opening {
    pub(crate) fn advance(self, host: &mut World, acted: &mut bool) -> OpeningProgress {
        match self {
            Self::Asked(asked) => {
                *acted = true;
                Self::start(host, *asked)
            }
            Self::Building(landing, mut build) => match check_ready(&mut build) {
                None => OpeningProgress::Opening(Self::Building(landing, build)),
                Some(built) => {
                    *acted = true;
                    Self::receive(host, landing, built)
                }
            },
            Self::Built(..) => OpeningProgress::Opening(self),
        }
    }

    fn start(host: &mut World, asked: AskedOpening) -> OpeningProgress {
        let AskedOpening {
            request,
            first_writes,
        } = asked;
        let unsent_from = host
            .get_resource::<DimCells>()
            .map_or_else(Tick::default, DimCells::next_tick);
        let collected = collect_dimension(host, &request, first_writes);
        let CollectedDimension {
            facts,
            columns,
            disk,
            parts,
        } = match collected {
            Ok(collected) => collected,
            Err(error) => return OpeningProgress::Ended(Err(error.into())),
        };
        let landing = Box::new(Landing {
            facts,
            columns,
            disk,
            unsent_from,
        });
        match dimension_pool(host) {
            Some(pool) => OpeningProgress::Opening(Self::Building(
                landing,
                pool.spawn(build_dimension(parts)),
            )),
            None => Self::receive(host, landing, wait_for(build_dimension(parts))),
        }
    }

    fn receive(
        host: &mut World,
        landing: Box<Landing>,
        built: Result<SubApp, DimSpawnError>,
    ) -> OpeningProgress {
        match built {
            Ok(sub_app) if host.contains_resource::<FirstStart>() => {
                OpeningProgress::Opening(Self::Built(landing, Box::new(SyncCell::new(sub_app))))
            }
            Ok(sub_app) => OpeningProgress::Ended(landing.land(host, sub_app)),
            Err(error) => OpeningProgress::Ended(Err(error.into())),
        }
    }
}

pub(crate) fn dimension_pool(host: &World) -> Option<&'static AsyncComputeTaskPool> {
    AsyncComputeTaskPool::try_get().filter(|_| world_placement(host) != WorldPlacement::Inline)
}

pub(crate) fn write_first_files(host: &World, files: WorldFiles) -> Result<(), StartError> {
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
    pub(crate) fn land(
        self,
        host: &mut World,
        mut sub_app: SubApp,
    ) -> Result<Entity, DimensionError> {
        let Self {
            facts,
            columns,
            disk,
            unsent_from,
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
        if let Err(error) = (facts.generator.attach)(host, label, sub_app.world_mut()) {
            host.despawn(label);
            return Err(DimSpawnError::from(error).into());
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
            let dim = Dim::new(
                facts.dimension,
                columns,
                SharedStore::held(disk, hosts.stores),
                unsent_from,
                facts.layout,
            );
            cells.add(label, sub_app, hosts.cells, dim);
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
    let holds_world_spawn = listed_world_spawn(host) == Some(&facts.dimension);
    host.get_resource_or_init::<RunningDimensions>()
        .insert(RunningDimension {
            label,
            key: facts.dimension.clone(),
            dimension_type: facts.recipe.dimension_type,
            has_weather: facts.has_weather,
            holds_world_spawn,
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
