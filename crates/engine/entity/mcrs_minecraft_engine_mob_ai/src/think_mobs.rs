use crate::MobAiState;
use crate::ai_memory::AiMemory;
use crate::ai_memory::AiStep;
use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_players::AiPlayers;
use crate::ai_players::Players;
use crate::block_goal_world::BlockGoalWorld;
use crate::senses::Senses;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_mob_navigation::MobBlocks;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_goals::MobGoals;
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
    senses: Senses,
    memory: &'static mut AiMemory,
    goals: &'static mut MobGoals,
    navigation: &'static mut Navigation,
    control: &'static mut MobControl,
    mob_ai: &'static mut MobAiState<A>,
}

struct ThinkPass<'a, A: 'static> {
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
    let pass = ThinkPass {
        tick: now,
        seed: *seed,
        blocks: MobBlocks {
            blocks: &blocks,
            table: &tables.collision,
        },
        players: AiPlayers(&players),
        panic_causes: &panic_causes,
    };
    thinkers
        .par_iter_mut()
        .for_each(|thinker| pass.think(thinker));
}

impl<A> ThinkPass<'_, A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn think(&self, thinker: ThinkerItem<'_, '_, A>) {
        let ThinkerItem {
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
        let world = BlockGoalWorld {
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
        };
        let control = control.into_inner();
        if mob_ai.0.holds_jump(&turn) {
            control.jump();
        }
        if !is_full_evaluation(tick_count, sensed.key.phase_offset()) {
            return;
        }
        let mut intents = Intents::default();
        let goals = goals.into_inner();
        let navigation = navigation.into_inner();
        mob_ai.0.evaluate(&turn, goals, &mut intents);
        goals.finish_evaluation(navigation, view.disabled, &mut intents);
        if let Some(look) = &intents.look {
            control.look(look);
        }
        if let Some(panic) = intents.panic {
            memory.set_panic(panic);
        }
    }
}
