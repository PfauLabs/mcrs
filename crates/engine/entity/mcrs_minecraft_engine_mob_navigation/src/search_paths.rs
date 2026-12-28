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
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_attributes::attribute_value;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_mob_control::raise_cauldrons;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_pathfind::FighterHealth;
use mcrs_minecraft_pathfind::GroundEvaluator;
use mcrs_minecraft_pathfind::MobInputs;
use mcrs_minecraft_pathfind::SearchLimits;
use mcrs_minecraft_pathfind::SearchRegion;
use mcrs_minecraft_pathfind::SearchScratch;
use mcrs_minecraft_pathfind::fall_limit;
use mcrs_minecraft_pathfind::find_path;
use mcrs_minecraft_volume::Volume;

use crate::MobBlocks;
use crate::PathBudget;
use crate::search_queue::QueuedSearch;
use crate::search_queue::SearchQueue;
use crate::search_traces::SearchTraces;
use crate::steer::control_input;
use crate::steer::steer;
use crate::walker::Walker;
use crate::walker::WalkerFacts;
use crate::walker::WalkerItem;

#[derive(QueryData)]
pub(crate) struct Fighter {
    health: Option<&'static Health>,
    attack_target: Option<&'static AttackTarget>,
    attributes: Option<&'static Attributes>,
}

#[derive(Default)]
pub(crate) struct SearchBuffers {
    scratch: SearchScratch,
    pub(crate) path: Path,
    traces: SearchTraces,
}

pub(crate) struct SearchPass<'a> {
    pub(crate) difficulty: Difficulty,
    pub(crate) tick: u64,
    pub(crate) blocks: &'a DimensionView<'a>,
    pub(crate) definitions: Option<&'a BlockDefinitions>,
    pub(crate) tables: &'a Tables,
    pub(crate) tracing: Tracing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tracing {
    On,
    Off,
}

pub(crate) fn search_paths(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    tables: Res<Baked<Tables>>,
    budget: Res<PathBudget>,
    mut queue: ResMut<SearchQueue>,
    mut walkers: Query<(Walker, Fighter)>,
    mut turns: Local<EntityHashMap<Option<QueuedSearch>>>,
    mut buffers: Local<Parallel<SearchBuffers>>,
    difficulty: Res<WorldDifficulty>,
    traces: Option<ResMut<SearchTraces>>,
    definitions: Option<Res<Blocks>>,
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
        difficulty: difficulty.difficulty(),
        blocks: &blocks,
        definitions: definitions.as_ref().map(|blocks| &*blocks.0),
        tables: &tables,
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
                if let Ok((walker, fighter)) = walker {
                    pass.seek(walker, &fighter, turns, buffers);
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
        fighter: &FighterItem<'_, '_>,
        turns: &EntityHashMap<Option<QueuedSearch>>,
        buffers: &mut SearchBuffers,
    ) {
        let (Ok(facts), Some((walk, control, steering))) = (
            walker.senses.facts(self.definitions, self.blocks),
            walker.drive,
        ) else {
            return;
        };
        let blocks = MobBlocks {
            blocks: self.blocks,
            table: &self.tables.collision,
        };
        let navigation = walker.navigation.into_inner();
        let walk = walk.into_inner();
        if let Some(Some(search)) = turns.get(&walker.mob) {
            let found = self.find(&blocks, &facts, fighter.health(), search, buffers);
            walk.accept(
                navigation,
                found.then_some(&mut buffers.path),
                &control_input(&blocks, self.tick, &facts, &steering),
                |at| blocks.holds(at, BlockFlags::WATER),
            );
            if self.tracing == Tracing::On && found && walk.path().is_some() {
                buffers
                    .traces
                    .record(walker.mob, search.request.target, &buffers.scratch);
            }
        }
        let control = control.into_inner();
        steer(
            &blocks, self.tick, &facts, navigation, walk, control, steering,
        );
    }

    pub(crate) fn find(
        &self,
        blocks: &MobBlocks<'_>,
        walker: &WalkerFacts<'_>,
        fighter: Option<FighterHealth>,
        search: &QueuedSearch,
        buffers: &mut SearchBuffers,
    ) -> bool {
        let state = &walker.state;
        let size = walker.size;
        let mut mob = MobInputs::new(
            QueryEntity {
                key: walker.key,
                position: state.position,
                fall_distance: state.fall_distance,
                shift: false,
                powder_snow_solid: false,
                walks_on_powder_snow: false,
            },
            Aabb::of_entity(state.position, size.width, size.height),
            size.width,
            size.height,
        );
        mob.on_ground = state.flags.on_ground;
        mob.step_height = walker.step_height;
        mob.in_floatable_fluid = walker.floats;
        mob.path.flags = walker.path_flags;
        if let Some(malus) = walker.malus {
            mob.path.malus = malus.clone();
        }
        mob.fall_limit = fall_limit(fighter, self.difficulty);
        let region = SearchRegion::new(
            mob.path.block_position,
            search.length,
            blocks.blocks.block_ys(),
        );
        let masked = BlockWorld {
            blocks: blocks.blocks,
            table: blocks.table,
        };
        let Some(mut evaluator) =
            GroundEvaluator::new(&masked, self.tables, &mob, &region, &mut buffers.scratch)
        else {
            return false;
        };
        let found = find_path(
            &mut evaluator,
            &[search.request.target],
            search.reach,
            SearchLimits {
                length: search.length,
                budget: search.nodes,
            },
            &mut buffers.path,
        )
        .is_some();
        raise_cauldrons(&mut buffers.path, |at| {
            blocks.holds(at, BlockFlags::CAULDRON)
        });
        found && !buffers.path.nodes.is_empty()
    }
}

impl FighterItem<'_, '_> {
    pub(crate) fn health(&self) -> Option<FighterHealth> {
        self.attack_target?.get()?;
        Some(FighterHealth {
            health: self.health?.state().health,
            max_health: attribute_value(self.attributes, Attribute::MaxHealth),
        })
    }
}
