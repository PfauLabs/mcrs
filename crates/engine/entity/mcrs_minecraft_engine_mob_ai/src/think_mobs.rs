use crate::MobAiState;
use crate::ai_candidates::AiCandidates;
use crate::ai_memory::AiMemory;
use crate::ai_memory::AiStep;
use crate::ai_players::AiPlayers;
use crate::ai_players::Players;
use crate::ai_tags::AiFloatableFluid;
use crate::ai_tags::AiPanicCauses;
use crate::alert_mobs::TargetAlert;
use crate::anger_mobs::UniversalAngerSpread;
use crate::block_goal_world::BlockGoalWorld;
use crate::senses::Senses;
use crate::target_outbox::OrderedRequest;
use crate::target_outbox::TargetOutbox;
use crate::target_outbox::plugin_release;
use crate::target_outbox::plugin_take;
use crate::target_outbox::queue_in_order;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Commands;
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
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_mob_navigation::MobBlocks;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_goals::TargetChange;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_ai::is_full_evaluation;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_random::WorldSeed;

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
    difficulty: Res<'w, WorldDifficulty>,
    floatable: Res<'w, AiFloatableFluid>,
    buffers: Local<'s, Parallel<(TargetOutbox, AiScratch)>>,
    requests: Local<'s, Vec<OrderedRequest>>,
    commands: Commands<'w, 's>,
    alerts: MessageWriter<'w, TargetAlert>,
    spreads: MessageWriter<'w, UniversalAngerSpread>,
}

struct ThinkPass<'a, A: 'static> {
    candidates: &'a AiCandidates<'a, 'a>,
    difficulty: Difficulty,
    floatable: AiFloatableFluid,
    universal_anger: bool,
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
    rules: Res<GameRules>,
    players: Players,
    panic_causes: Res<AiPanicCauses<A>>,
    mut thinkers: Query<Thinker<A>, With<Contacts>>,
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
        floatable,
        buffers,
        requests,
        commands,
        alerts,
        spreads,
    } = &mut targeting;
    let pass = ThinkPass {
        candidates,
        difficulty: difficulty.difficulty(),
        floatable: **floatable,
        universal_anger: rules.is_on(GameRule::UniversalAnger),
        tick: now,
        seed: *seed,
        blocks: MobBlocks {
            blocks: &blocks,
            table: &tables.collision,
        },
        players: AiPlayers(&players),
        panic_causes: &panic_causes,
    };
    let gathering = &**buffers;
    thinkers.par_iter_mut().for_each_init(
        || gathering.borrow_local_mut(),
        |buffers, thinker| {
            let (outbox, scratch) = &mut **buffers;
            pass.think(thinker, outbox, scratch);
        },
    );
    for (outbox, _) in buffers.iter_mut() {
        outbox.drain_into(requests, alerts, spreads);
    }
    queue_in_order(requests, commands.reborrow());
}

impl<A> ThinkPass<'_, A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn think(
        &self,
        thinker: ThinkerItem<'_, '_, A>,
        outbox: &mut TargetOutbox,
        scratch: &mut AiScratch,
    ) {
        let ThinkerItem {
            entity,
            senses,
            memory,
            goals,
            navigation,
            control,
            mut mob_ai,
        } = thinker;
        let Some(sensed) = senses.sensed(self.floatable) else {
            return;
        };
        let step = if self.blocks.takes_step(sensed.position, sensed.held) {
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
            mob_ai.0.idle_reset_range(),
            step,
            goals.mind_progress(&navigation),
            &sensed,
        );
        let AiStep::Run { tick_count } = step else {
            return;
        };
        let full = is_full_evaluation(tick_count, sensed.key.phase_offset());
        if !full && !goals.has_work_between_evaluations() {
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
            combat: senses.combat_facts(&sensed, self.difficulty, self.universal_anger, self.tick),
        };
        let mut intents = Intents::default();
        let goals = goals.into_inner();
        let navigation = navigation.into_inner();
        let key = sensed.key;
        let change = if full {
            goals.begin_evaluation(turn.combat.attack_target);
            mob_ai.0.evaluate(&turn, goals, &mut intents, scratch);
            goals.finish_evaluation(navigation, view.disabled, &mut intents)
        } else {
            mob_ai.0.tick(&turn, goals, &mut intents);
            goals.apply_intents(navigation, &mut intents);
            TargetChange::default()
        };
        if let Some(target) = change.release {
            outbox.push(key, plugin_release(entity, target));
        }
        outbox.post(entity, key, &intents);
        if let Some(target) = change.take {
            outbox.push(key, plugin_take(entity, target));
        }
        if intents.look.is_some() || intents.jump {
            let control = control.into_inner();
            if let Some(look) = &intents.look {
                control.look(look);
            }
            if intents.jump {
                control.jump();
            }
        }
        if let Some(panic) = intents.panic {
            memory.set_panic(panic);
        }
    }
}
