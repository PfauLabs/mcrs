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
    lights: StagePool,
    stores: StagePool,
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
        Self {
            cells: StagePool::new("cells", stage_threads.unwrap_or(cpus)),
            lights: StagePool::new("lights", stage_threads.unwrap_or(cpus)),
            stores: StagePool::new("stores", store_threads.unwrap_or(stores)),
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
    #[must_use]
    pub fn of(host: &'a World) -> Self {
        if let Some(pools) = host.get_resource::<StagePools>() {
            return Self {
                cells: StageHost::Pool(&pools.cells),
                lights: StageHost::Pool(&pools.lights),
                stores: StageHost::Pool(&pools.stores),
            };
        }
        let cells = match host.get_resource::<WorldPlacement>() {
            None | Some(WorldPlacement::Inline) => Placement::Inline,
            Some(WorldPlacement::Thread | WorldPlacement::Pool) => Placement::Thread,
        };
        Self {
            cells: StageHost::Placed(cells),
            lights: StageHost::Placed(Placement::Thread),
            stores: StageHost::Placed(Placement::Thread),
        }
    }
}
