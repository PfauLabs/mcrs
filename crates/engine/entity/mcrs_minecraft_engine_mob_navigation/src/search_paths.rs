use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::With;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_utils::Parallel;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_pathfind::GroundEvaluator;
use mcrs_minecraft_pathfind::MobInputs;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_pathfind::SearchLimits;
use mcrs_minecraft_pathfind::SearchRegion;
use mcrs_minecraft_pathfind::SearchScratch;
use mcrs_minecraft_pathfind::find_path;

use crate::MobBlocks;
use crate::PathBudget;
use crate::search_queue::QueuedSearch;
use crate::search_queue::SearchQueue;
use crate::search_traces::SearchTraces;
use crate::steer::control_input;
use crate::steer::steer;
use crate::walker::Walker;
use crate::walker::WalkerBody;
use crate::walker::WalkerItem;

#[derive(Default)]
pub(crate) struct SearchBuffers {
    scratch: SearchScratch,
    path: Path,
    traces: SearchTraces,
}

struct SearchPass<'a> {
    tick: u64,
    blocks: MobBlocks<'a>,
    masked: BlockWorld<'a, DimensionView<'a>>,
    tables: &'a Tables,
    types: &'a PathTypeTable,
    tracing: Tracing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tracing {
    On,
    Off,
}

pub(crate) fn search_paths(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    tables: Res<Baked<Tables>>,
    types: Res<PathTypeTable>,
    budget: Res<PathBudget>,
    mut queue: ResMut<SearchQueue>,
    mut walkers: Query<Walker>,
    mut turns: Local<EntityHashMap<Option<QueuedSearch>>>,
    mut buffers: Local<Parallel<SearchBuffers>>,
    traces: Option<ResMut<SearchTraces>>,
) {
    turns.clear();
    let granted = queue.sort_and_count_granted(*budget);
    turns.extend(
        queue
            .0
            .drain(..)
            .enumerate()
            .map(|(index, search)| (search.mob, (index < granted).then_some(search))),
    );
    let (Some(blocks), Ok(tick)) = (world.get(*dimension), u64::try_from(time.0)) else {
        return;
    };
    let pass = SearchPass {
        tick,
        blocks: MobBlocks {
            blocks: &blocks,
            table: &tables.collision,
        },
        masked: BlockWorld {
            blocks: &blocks,
            table: &tables.collision,
        },
        tables: &tables,
        types: &types,
        tracing: if traces.is_some() {
            Tracing::On
        } else {
            Tracing::Off
        },
    };
    let turns = &*turns;
    walkers
        .par_iter_many_unique_mut(turns.keys())
        .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
        .for_each_init(
            || buffers.borrow_local_mut(),
            |buffers, walker| {
                if let Ok(walker) = walker {
                    pass.seek(walker, turns, buffers);
                }
            },
        );
    if let Some(mut traces) = traces {
        for buffers in buffers.iter_mut() {
            traces.append(&mut buffers.traces);
        }
    }
}

impl SearchPass<'_> {
    fn seek(
        &self,
        walker: WalkerItem<'_, '_>,
        turns: &EntityHashMap<Option<QueuedSearch>>,
        buffers: &mut SearchBuffers,
    ) {
        let Some(body) = walker.senses.body() else {
            return;
        };
        let navigation = walker.navigation.into_inner();
        let walk = walker.walk.into_inner();
        if let Some(Some(search)) = turns.get(&walker.mob) {
            let found = self.find(&body, search, buffers);
            walk.accept(
                navigation,
                found.then_some(&mut buffers.path),
                &control_input(&self.blocks, self.tick, &body, &walker.steering),
                |at| self.blocks.holds(at, BlockFlags::CAULDRON),
                |at| self.blocks.holds(at, BlockFlags::WATER),
            );
            if self.tracing == Tracing::On && found && walk.path().is_some() {
                buffers
                    .traces
                    .record(walker.mob, search.request.target, &buffers.scratch);
            }
        }
        let control = walker.control.into_inner();
        let steering = walker.steering;
        steer(
            &self.blocks,
            self.tick,
            &body,
            navigation,
            walk,
            control,
            steering,
        );
    }

    fn find(
        &self,
        walker: &WalkerBody<'_>,
        search: &QueuedSearch,
        buffers: &mut SearchBuffers,
    ) -> bool {
        let body = walker.body;
        let size = walker.size;
        let mut mob = MobInputs::new(
            QueryEntity {
                key: walker.key,
                position: body.position,
                fall_distance: body.fall_distance,
                shift: false,
                powder_snow_solid: false,
                walks_on_powder_snow: false,
            },
            Aabb::of_body(body.position, size.width, size.height),
            size.width,
            size.height,
        );
        mob.on_ground = body.flags.on_ground;
        mob.step_height = walker.step_height;
        if let Some(malus) = walker.malus {
            mob.path.malus = malus.clone();
        }
        let region = SearchRegion::new(
            mob.path.block_position,
            search.length,
            self.blocks.build_height(),
        );
        let Some(mut evaluator) = GroundEvaluator::new(
            &self.masked,
            self.tables,
            self.types,
            &mob,
            &region,
            &mut buffers.scratch,
        ) else {
            return false;
        };
        find_path(
            &mut evaluator,
            &[search.request.target],
            search.reach,
            SearchLimits {
                length: search.length,
                budget: search.nodes,
            },
            &mut buffers.path,
        )
        .is_some()
    }
}
