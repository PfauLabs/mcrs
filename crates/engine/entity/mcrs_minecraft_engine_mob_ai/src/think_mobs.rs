use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::Single;
use bevy_ecs::world::Mut;
use bevy_utils::Parallel;
use core::mem;
use mcrs_minecraft_damage::HitRecord;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity_motion_state::MobIntent;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRow;
use mcrs_minecraft_mob_ai::PlayerTable;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_ai::think;
use mcrs_minecraft_random::WorldSeed;

use crate::AiBody;
use crate::AiCadence;
use crate::AiDriver;
use crate::AiWake;
use crate::BlockGoalWorld;
use crate::MobAiState;
use crate::PendingIntents;
use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_window::AiWindow;
use crate::player_table::AiPlayers;
use crate::sensed::Sensed;

type Thinkers<'w, 's, A> = Query<
    'w,
    's,
    (
        &'static MotionId,
        &'static MotionState,
        Option<&'static Vitals>,
        Option<&'static HitRecord>,
        &'static mut AiBody,
        &'static mut MobIntent,
        &'static mut MobAiState<A>,
        &'static AiCadence,
        &'static mut AiWake,
        &'static mut PendingIntents,
    ),
>;

type Thinker<'a, A> = (
    &'a MotionId,
    &'a MotionState,
    Option<&'a Vitals>,
    Option<&'a HitRecord>,
    Mut<'a, AiBody>,
    Mut<'a, MobIntent>,
    Mut<'a, MobAiState<A>>,
    &'a AiCadence,
    Mut<'a, AiWake>,
    Mut<'a, PendingIntents>,
);

#[derive(Debug, Default)]
pub(crate) struct ThinkScratch {
    players: Vec<PlayerRow>,
    mobs: u64,
    evaluations: u64,
}

struct ThinkPass<'a, A: 'static> {
    tick: u64,
    seed: WorldSeed,
    max_lag: u8,
    players: &'a PlayerTable,
    panic_causes: &'a AiPanicCauses<A>,
    world: &'a BlockGoalWorld<'a, DimensionView<'a>>,
}

pub(crate) fn think_mobs<A>(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    tables: Res<PhysicsTables>,
    players: Res<AiPlayers>,
    panic_causes: Res<AiPanicCauses<A>>,
    mut thinkers: Thinkers<A>,
    mut ai: ResMut<AiDriver<A>>,
    mut window: ResMut<AiWindow<A>>,
    mut threads: Local<Parallel<ThinkScratch>>,
) where
    A: for<'a, 'w> MobAi<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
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
    let Some(tick) = ai.begin_tick(now) else {
        tracing::error!(
            game_time = now,
            "the mob AI skips a pass: the game time did not advance since its last pass"
        );
        return;
    };
    let goal_world = BlockGoalWorld::new(&blocks, tables.collision());
    let pass = ThinkPass {
        tick,
        seed: ai.seed(),
        max_lag: ai.max_lag(),
        players: &players.0,
        panic_causes: &panic_causes,
        world: &goal_world,
    };
    let shared = &*threads;
    thinkers.par_iter_mut().for_each_init(
        || shared.borrow_local_mut(),
        |scratch, thinker| {
            pass.think(scratch, thinker);
        },
    );
    let mut mobs = 0;
    let mut evaluations = 0;
    for scratch in threads.iter_mut() {
        mobs += mem::take(&mut scratch.mobs);
        evaluations += mem::take(&mut scratch.evaluations);
    }
    if ai.count(evaluations).is_none() {
        tracing::error!("the count of mob AI evaluations is at the maximum");
    }
    window.record(tick, mobs, evaluations);
}

impl<A> ThinkPass<'_, A>
where
    A: for<'a, 'w> MobAi<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    fn think(&self, scratch: &mut ThinkScratch, thinker: Thinker<'_, A>) {
        let (id, state, vitals, hits, body, mut intent, mob_ai, cadence, wake, pending) = thinker;
        let sensed = Sensed {
            state: &state.0,
            vitals,
            hits,
        };
        let body = body.into_inner();
        let mob_ai = &mut mob_ai.into_inner().0;
        let wake = wake.into_inner();
        let pending = &mut pending.into_inner().0;
        scratch.mobs += 1;
        let observed = body.observe(self.panic_causes, self.players, self.tick, id.0, sensed);
        if let Some(intents) = pending.take() {
            body.apply(&intents, sensed.state);
        }
        let ended_before = wake.ended_path.take();
        if let Some((steered, ended)) = body.steer(self.world, self.tick, sensed) {
            intent.set_if_neq(steered);
            wake.ended_path = ended;
        }
        let woken =
            observed.struck || observed.idle_reset || observed.resumed || ended_before.is_some();
        let cadence = cadence.0;
        scratch.players.clear();
        if (woken || wake.tick <= self.tick) && cadence.is_full_evaluation(self.tick) {
            self.players.collect_near(
                observed.view.position,
                mob_ai.rules().player_range,
                &mut scratch.players,
            );
        }
        let turn = Turn {
            tick: self.tick,
            seed: self.seed,
            max_lag: self.max_lag,
            cadence,
            view: &observed.view,
            players: &scratch.players,
            world: self.world,
        };
        let Some(intents) = think(mob_ai, &mut wake.tick, cadence, woken, &turn) else {
            return;
        };
        scratch.evaluations += 1;
        if !intents.is_empty() {
            *pending = Some(intents);
        }
    }
}
