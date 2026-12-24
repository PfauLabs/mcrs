use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_utils::Parallel;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_pathfind::GroundEvaluator;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pathfind::MobInputs;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_pathfind::SearchLimits;
use mcrs_minecraft_pathfind::SearchRegion;
use mcrs_minecraft_pathfind::SearchScratch;
use mcrs_minecraft_pathfind::find_path;

use crate::BlockGoalWorld;
use crate::PathBudget;
use crate::ai_memory::AiMemory;
use crate::path_types::PathTypes;
use crate::search_queue::QueuedSearch;
use crate::search_queue::SearchQueue;
use crate::sensed::Sensed;
use crate::sensed::Senses;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Seeker {
    mob: Entity,
    senses: Senses,
    memory: &'static mut AiMemory,
    steering: &'static mut Steering,
}

#[derive(Default)]
pub(crate) struct SearchBuffers {
    scratch: SearchScratch,
    path: Path,
}

#[derive(Clone, Copy)]
pub(crate) enum Turn {
    Search(QueuedSearch),
    Wait,
}

struct SearchPass<'a> {
    tick: u64,
    world: BlockGoalWorld<'a>,
    blocks: BlockWorld<'a, DimensionView<'a>>,
    tables: &'a Tables,
    types: &'a PathTypeTable,
}

pub(crate) fn search_paths(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    tables: Res<Baked<Tables>>,
    types: Res<PathTypes>,
    budget: Res<PathBudget>,
    mut queue: ResMut<SearchQueue>,
    mut seekers: Query<Seeker>,
    mut turns: Local<EntityHashMap<Turn>>,
    buffers: Local<Parallel<SearchBuffers>>,
) {
    turns.clear();
    let granted = queue.sort_and_count_granted(*budget);
    turns.extend(queue.0.drain(..).enumerate().map(|(index, search)| {
        let turn = if index < granted {
            Turn::Search(search)
        } else {
            Turn::Wait
        };
        (search.mob, turn)
    }));
    let (Some(blocks), Ok(tick)) = (world.get(*dimension), u64::try_from(time.0)) else {
        return;
    };
    let pass = SearchPass {
        tick,
        world: BlockGoalWorld::new(&blocks, &tables.collision),
        blocks: BlockWorld {
            blocks: &blocks,
            table: &tables.collision,
        },
        tables: &tables,
        types: &types.0,
    };
    let turns = &*turns;
    seekers
        .par_iter_many_unique_mut(turns.keys())
        .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
        .for_each_init(
            || buffers.borrow_local_mut(),
            |buffers, seeker| {
                if let Ok(seeker) = seeker {
                    pass.seek(seeker, turns, buffers);
                }
            },
        );
}

impl SearchPass<'_> {
    fn seek(
        &self,
        seeker: SeekerItem<'_, '_>,
        turns: &EntityHashMap<Turn>,
        buffers: &mut SearchBuffers,
    ) {
        let SeekerItem {
            mob,
            senses,
            memory,
            steering,
        } = seeker;
        let sensed = senses.sensed();
        let memory = memory.into_inner();
        if let Some(Turn::Search(search)) = turns.get(&mob) {
            let found = self.find(sensed, search, buffers);
            memory.accept_path(
                found.then_some(&mut buffers.path),
                &self.world,
                self.tick,
                sensed,
                &steering,
            );
        }
        memory.steer(&self.world, self.tick, sensed, steering);
    }

    fn find(&self, sensed: Sensed<'_>, search: &QueuedSearch, buffers: &mut SearchBuffers) -> bool {
        let body = sensed.body;
        let size = sensed.size;
        let mut mob = MobInputs::new(
            QueryEntity {
                key: sensed.key,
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
        mob.step_height = sensed.attributes.value_or_default(Attribute::StepHeight) as f32;
        let costs = search.rules.path_costs.iter();
        mob.path.malus = MalusTable::new(costs.map(|cost| (cost.kind, cost.malus)));
        let height = self.world.build_height();
        let region = SearchRegion::new(
            mob.path.block_position,
            search.length,
            height.min..=height.max,
        );
        let Some(mut evaluator) = GroundEvaluator::new(
            &self.blocks,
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
            search.request.reach,
            SearchLimits {
                length: search.length,
                budget: search.nodes,
            },
            &mut buffers.path,
        )
        .is_some()
    }
}
