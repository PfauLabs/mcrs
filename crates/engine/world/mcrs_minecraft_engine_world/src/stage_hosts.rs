use std::num::NonZeroUsize;

use bevy_ecs::prelude::Resource;
use bevy_ecs::world::World;
use mcrs_engine_link::{Placement, StageHost, StagePool};

use crate::world_placement::WorldPlacement;

const MIN_STORE_THREADS: usize = 2;
const MAX_STORE_THREADS: usize = 4;
const CPUS_PER_STORE_THREAD: usize = 4;

#[derive(Resource, Clone)]
pub(crate) struct StagePools {
    cells: StagePool,
    lights: Option<StagePool>,
    stores: StagePool,
    stage_threads: NonZeroUsize,
}

impl StagePools {
    pub(crate) fn new(
        stage_threads: Option<NonZeroUsize>,
        store_threads: Option<NonZeroUsize>,
    ) -> Self {
        let cpus = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        let stores =
            (cpus.get() / CPUS_PER_STORE_THREAD).clamp(MIN_STORE_THREADS, MAX_STORE_THREADS);
        let stores = NonZeroUsize::new(stores).unwrap_or(NonZeroUsize::MIN);
        let stage_threads = stage_threads.unwrap_or(cpus);
        Self {
            cells: StagePool::new("cells", stage_threads),
            lights: None,
            stores: StagePool::new("stores", store_threads.unwrap_or(stores)),
            stage_threads,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StageHosts<'a> {
    pub cells: StageHost<'a>,
    pub lights: StageHost<'a>,
    pub stores: StageHost<'a>,
}

impl<'a> StageHosts<'a> {
    pub fn open_lights(host: &mut World) {
        if let Some(mut pools) = host.get_resource_mut::<StagePools>()
            && pools.lights.is_none()
        {
            pools.lights = Some(StagePool::new("lights", pools.stage_threads));
        }
    }

    #[must_use]
    pub fn of(host: &'a World) -> Self {
        let thread = StageHost::Placed(Placement::Thread);
        if let Some(pools) = host.get_resource::<StagePools>() {
            return Self {
                cells: StageHost::Pool(&pools.cells),
                lights: pools.lights.as_ref().map_or(thread, StageHost::Pool),
                stores: StageHost::Pool(&pools.stores),
            };
        }
        let inline = StageHost::Placed(Placement::Inline);
        match host.get_resource::<WorldPlacement>() {
            Some(WorldPlacement::Inline) => Self {
                cells: inline,
                lights: inline,
                stores: inline,
            },
            None => Self {
                cells: inline,
                lights: thread,
                stores: thread,
            },
            Some(WorldPlacement::Thread | WorldPlacement::Pool) => Self {
                cells: thread,
                lights: thread,
                stores: thread,
            },
        }
    }
}
