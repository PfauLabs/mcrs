use crate::MobAiState;
use crate::ai_candidates::AiCandidates;
use crate::ai_memory::AiMemory;
use crate::ai_memory::AiStep;
use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_players::AiPlayers;
use crate::ai_players::Players;
use crate::alert_mobs::TargetAlert;
use crate::block_goal_world::BlockGoalWorld;
use crate::senses::Senses;
use crate::target_outbox::TargetOutbox;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use bevy_ecs::system::SystemParam;
use bevy_utils::Parallel;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob_navigation::MobBlocks;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::CombatFacts;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_ai::is_full_evaluation;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_random::WorldSeed;

const HURT_BY_TICKS: u64 = 100;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Thinker<A: Send + Sync + 'static> {
    entity: Entity,
    senses: Senses,
    memory: &'static mut AiMemory,
    goals: &'static mut MobGoals,
    navigation: &'static mut Navigation,
    control: &'static mut MobControl,
    mob_ai: &'static mut MobAiState<A>,
}

#[derive(SystemParam)]
pub(crate) struct Targeting<'w, 's> {
    candidates: AiCandidates<'w, 's>,
    difficulty: Option<Res<'w, WorldDifficulty>>,
    outbox: Local<'s, Parallel<TargetOutbox>>,
    requests: MessageWriter<'w, AttackTargetRequest>,
    alerts: MessageWriter<'w, TargetAlert>,
}

struct ThinkPass<'a, A: 'static> {
    candidates: &'a AiCandidates<'a, 'a>,
    difficulty: Difficulty,
    tick: u64,
    seed: WorldSeed,
    blocks: MobBlocks<'a>,
    players: AiPlayers<'a, 'a, 'a>,
    panic_causes: &'a AiPanicCauses<A>,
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
    mut targeting: Targeting,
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
    let Targeting {
        candidates,
        difficulty,
        outbox,
        requests,
        alerts,
    } = &mut targeting;
    let pass = ThinkPass {
        candidates,
        difficulty: difficulty
            .as_deref()
            .copied()
            .unwrap_or_default()
            .difficulty(),
        tick: now,
        seed: *seed,
        blocks: MobBlocks {
            blocks: &blocks,
            table: &tables.collision,
        },
        players: AiPlayers(&players),
        panic_causes: &panic_causes,
    };
    let gathering = &**outbox;
    thinkers.par_iter_mut().for_each_init(
        || gathering.borrow_local_mut(),
        |outbox, thinker| pass.think(thinker, outbox),
    );
    for outbox in outbox.iter_mut() {
        outbox.send(requests, alerts);
    }
}

impl<A> ThinkPass<'_, A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn think(&self, thinker: ThinkerItem<'_, '_, A>, outbox: &mut TargetOutbox) {
        let ThinkerItem {
            entity,
            senses,
            memory,
            goals,
            navigation,
            control,
            mut mob_ai,
        } = thinker;
        let Some(sensed) = senses.sensed() else {
            return;
        };
        let step = if self.blocks.takes_step(sensed.body.position, sensed.held) {
            AiStep::Run {
                tick_count: u64::from(senses.age.get()).saturating_add(1),
            }
        } else {
            AiStep::Skip
        };
        let memory = memory.into_inner();
        let view = memory.observe(
            self.panic_causes,
            &self.players,
            mob_ai.0.rules(),
            step,
            goals.mind_progress(&navigation),
            &sensed,
        );
        let AiStep::Run { tick_count } = step else {
            return;
        };
        if !is_full_evaluation(tick_count, sensed.key.phase_offset()) {
            return;
        }
        let world = BlockGoalWorld {
            candidates: self.candidates,
            blocks: self.blocks,
            malus: sensed.malus,
        };
        let turn = Turn {
            tick: self.tick,
            tick_count,
            seed: self.seed,
            view: &view,
            players: &self.players,
            world: &world,
            combat: CombatFacts {
                kind: sensed.combat.kind,
                bounds: sensed.combat.bounds,
                follow_range: sensed.combat.follow_range,
                difficulty: self.difficulty,
                attack_target: sensed.combat.attack_target,
                hurt_by: sensed
                    .combat
                    .hurt_by
                    .filter(|hurt_by| self.tick.saturating_sub(hurt_by.tick) <= HURT_BY_TICKS),
                anger: sensed.combat.anger,
            },
        };
        let mut intents = Intents::default();
        let goals = goals.into_inner();
        let navigation = navigation.into_inner();
        mob_ai.0.evaluate(&turn, goals, &mut intents);
        outbox.post(entity, turn.combat.attack_target, &intents);
        goals.finish_evaluation(navigation, view.disabled, &mut intents);
        if let Some(look) = &intents.look {
            control.into_inner().look(look);
        }
        if let Some(panic) = intents.panic {
            memory.set_panic(panic);
        }
    }
}
