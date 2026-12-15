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
use mcrs_minecraft_brain::MobBrain;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_brain::PlayerTable;
use mcrs_minecraft_brain::Turn;
use mcrs_minecraft_brain::think;
use mcrs_minecraft_brain_stage::PanicCauses;
use mcrs_minecraft_damage::HitRecord;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity_motion_state::MobIntent;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_volume::BlockVolume;

use crate::BlockGoalWorld;
use crate::BrainCadence;
use crate::BrainState;
use crate::BrainWake;
use crate::MobAi;
use crate::MobMind;
use crate::PendingIntents;
use crate::ai_window::AiWindow;
use crate::brain_panic_causes::BrainPanicCauses;
use crate::player_table::BrainPlayers;
use crate::sensed::Sensed;

type Minds<'w, 's, B> = Query<
    'w,
    's,
    (
        &'static MotionId,
        &'static MotionState,
        Option<&'static Vitals>,
        Option<&'static HitRecord>,
        &'static mut BrainState,
        &'static mut MobIntent,
        &'static mut MobMind<B>,
        &'static BrainCadence,
        &'static mut BrainWake,
        &'static mut PendingIntents,
    ),
>;

type Mind<'a, B> = (
    &'a MotionId,
    &'a MotionState,
    Option<&'a Vitals>,
    Option<&'a HitRecord>,
    Mut<'a, BrainState>,
    Mut<'a, MobIntent>,
    Mut<'a, MobMind<B>>,
    &'a BrainCadence,
    Mut<'a, BrainWake>,
    Mut<'a, PendingIntents>,
);

#[derive(Debug, Default)]
pub(crate) struct ThinkScratch {
    players: Vec<PlayerRow>,
    mobs: u64,
    evaluations: u64,
}

struct AiTick<'a, V> {
    tick: u64,
    seed: WorldSeed,
    max_lag: u8,
    players: &'a PlayerTable,
    panic_causes: &'a PanicCauses,
    world: &'a BlockGoalWorld<'a, V>,
}

pub(crate) fn think_mobs<B>(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: Res<PhysicsTables>,
    players: Res<BrainPlayers>,
    panic_causes: Res<BrainPanicCauses<B>>,
    mut minds: Minds<B>,
    mut ai: ResMut<MobAi<B>>,
    mut window: ResMut<AiWindow<B>>,
    mut threads: Local<Parallel<ThinkScratch>>,
) where
    B: for<'a, 'w> MobBrain<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let Some(tick) = ai.begin_tick() else {
        tracing::error!("the mob AI stops: its tick counter is at the maximum");
        return;
    };
    let goal_world = BlockGoalWorld::new(&blocks, tables.collision());
    let pass = AiTick {
        tick,
        seed: ai.seed(),
        max_lag: ai.max_lag(),
        players: &players.0,
        panic_causes: &panic_causes.causes,
        world: &goal_world,
    };
    let shared = &*threads;
    minds.par_iter_mut().for_each_init(
        || shared.borrow_local_mut(),
        |scratch, mind| {
            pass.think(scratch, mind);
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

impl<V: BlockVolume> AiTick<'_, V> {
    fn think<B>(&self, scratch: &mut ThinkScratch, mind: Mind<'_, B>)
    where
        B: for<'a> MobBrain<BlockGoalWorld<'a, V>> + Send + Sync + 'static,
    {
        let (id, state, vitals, hits, brain, mut intent, mind, cadence, wake, pending) = mind;
        let sensed = Sensed {
            state: &state.0,
            vitals,
            hits,
        };
        let brain = brain.into_inner();
        let mind = &mut mind.into_inner().0;
        let wake = wake.into_inner();
        let pending = &mut pending.into_inner().0;
        scratch.mobs += 1;
        let observed = brain.observe(self.panic_causes, self.players, self.tick, id.0, sensed);
        if let Some(intents) = pending.take() {
            brain.apply(&intents, sensed.state);
        }
        let ended_before = wake.ended_path.take();
        if let Some((steered, ended)) = brain.steer(self.world, self.tick, sensed) {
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
                mind.rules().player_range,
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
        let Some(intents) = think(mind, &mut wake.tick, cadence, woken, &turn) else {
            return;
        };
        scratch.evaluations += 1;
        if !intents.is_empty() {
            *pending = Some(intents);
        }
    }
}
