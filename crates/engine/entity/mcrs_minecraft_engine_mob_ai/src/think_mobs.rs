use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::prelude::With;
use bevy_ecs::prelude::Without;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_ecs::system::SystemParam;
use bevy_utils::Parallel;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::takes_step;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_ai::is_full_evaluation;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_random::WorldSeed;
use mcrs_voxel::BlockPos;

use crate::BlockGoalWorld;
use crate::MobAiState;
use crate::ai_memory::AiMemory;
use crate::ai_memory::AiStep;
use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_players::AiPlayers;
use crate::ai_players::Players;
use crate::path_targets::PathTargets;
use crate::search_queue::QueuedSearch;
use crate::search_queue::SearchQueue;
use crate::sensed::Senses;
use crate::shape_changes::ShapeChanges;
use crate::sight_blocks::SightBlocks;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Thinker<A: Send + Sync + 'static> {
    mob: Entity,
    senses: Senses,
    age: &'static Age,
    held: Has<MotionHold>,
    memory: &'static mut AiMemory,
    steering: &'static mut Steering,
    mob_ai: &'static mut MobAiState<A>,
}

#[derive(SystemParam)]
pub(crate) struct PathParts<'w, 's> {
    types: Res<'w, PathTypeTable>,
    changes: Res<'w, ShapeChanges>,
    mobs: Option<Res<'w, MobIndex>>,
    bodies: Query<'w, 's, (&'static EntityUuid, &'static Body)>,
    requests: Local<'s, Parallel<Vec<QueuedSearch>>>,
    queue: ResMut<'w, SearchQueue>,
}

struct ThinkPass<'a, A: 'static> {
    tick: u64,
    seed: WorldSeed,
    world: BlockGoalWorld<'a>,
    sections: &'a SightBlocks<'a>,
    targets: PathTargets<'a>,
    changes: &'a [BlockPos],
    requests: &'a Parallel<Vec<QueuedSearch>>,
    panic_causes: &'a AiPanicCauses<A>,
}

pub(crate) fn decay_steering(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    mut mobs: Query<(&Body, Has<MotionHold>, &mut Steering), (With<Mob>, Without<Dying>)>,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let sections = SightBlocks(&blocks);
    mobs.par_iter_mut().for_each(|(body, held, mut steering)| {
        if takes_step(&sections, body.state().position, held) {
            let mut next = *steering;
            next.decay();
            steering.set_if_neq(next);
        }
    });
}

pub(crate) fn think_mobs<A>(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    seed: Res<WorldSeed>,
    tables: Res<Baked<Tables>>,
    players: Players,
    panic_causes: Res<AiPanicCauses<A>>,
    mut thinkers: Query<Thinker<A>>,
    mut paths: PathParts,
    mut last_pass: Local<Option<u64>>,
) where
    A: MobAi + Send + Sync + 'static,
{
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let Ok(now) = u64::try_from(time.0) else {
        tracing::error!(
            game_time = time.0,
            "the mob AI stops: the game time is negative"
        );
        return;
    };
    if last_pass.is_some_and(|last| last >= now) {
        tracing::error!(
            game_time = now,
            "the mob AI skips a pass: the game time did not advance since its last pass"
        );
        return;
    }
    *last_pass = Some(now);
    let sections = SightBlocks(&blocks);
    let players = AiPlayers(&players);
    let pass = ThinkPass {
        tick: now,
        seed: *seed,
        world: BlockGoalWorld::new(&blocks, &tables.collision),
        sections: &sections,
        targets: PathTargets {
            players: &players,
            mobs: paths.mobs.as_deref(),
            bodies: &paths.bodies,
            blocks: &sections,
            types: &paths.types,
        },
        changes: &paths.changes.0,
        requests: &paths.requests,
        panic_causes: &panic_causes,
    };
    thinkers
        .par_iter_mut()
        .for_each(|thinker| pass.think(thinker));
    for requests in paths.requests.iter_mut().filter(|list| !list.is_empty()) {
        paths.queue.0.append(requests);
    }
}

impl<A> ThinkPass<'_, A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn think(&self, thinker: ThinkerItem<'_, '_, A>) {
        let ThinkerItem {
            mob,
            senses,
            age,
            held,
            memory,
            steering,
            mut mob_ai,
        } = thinker;
        let Some(sensed) = senses.sensed() else {
            return;
        };
        let step = if takes_step(self.sections, sensed.body.position, held) {
            AiStep::Run {
                tick_count: u64::from(age.get()).saturating_add(1),
            }
        } else {
            AiStep::Skip
        };
        let memory = memory.into_inner();
        let observed = memory.observe(
            self.panic_causes,
            self.targets.players,
            mob_ai.0.rules(),
            step,
            sensed,
        );
        memory.notice_changes(sensed.body, self.changes, self.tick);
        let AiStep::Run { tick_count } = observed.step else {
            return;
        };
        if is_full_evaluation(tick_count, sensed.key.phase_offset()) {
            let turn = Turn {
                tick: self.tick,
                tick_count,
                seed: self.seed,
                view: &observed.view,
                players: self.targets.players,
                world: &self.world,
            };
            let mut intents = Intents::default();
            mob_ai.0.evaluate(&turn, &mut intents);
            memory.apply(&intents, self.tick);
        }
        match memory.search_request(&self.world, &self.targets, self.tick, sensed) {
            Some(request) => {
                let search = QueuedSearch::new(mob, sensed, request, mob_ai.0.rules());
                self.requests.scope(|requests| requests.push(search));
            }
            None => memory.steer(&self.world, self.tick, sensed, steering),
        }
    }
}
