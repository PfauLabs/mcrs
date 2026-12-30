use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_goals::{Goals, KeyedGoal, MobGoals};
use mcrs_minecraft_mob_ai::{
    AiRules, AiScratch, GoalWorld, MobAi, PlayerRows, TargetCandidates, Turn,
};
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_vanilla_mob_goals::{IDLE_RULES, IdleGoal, IdleGoals, WalkValue};

const IDLE_GOALS: [IdleGoal; 3] = [
    IdleGoal::Stroll {
        speed: 1.0,
        walk: WalkValue::PreferGrass,
    },
    IdleGoal::LookAtPlayer { range: 6.0 },
    IdleGoal::LookAround,
];

const GOALS: [KeyedGoal; 3] = [
    IDLE_GOALS[0].keyed(6),
    IDLE_GOALS[1].keyed(7),
    IDLE_GOALS[2].keyed(8),
];

/// A mind with the idle goals of the vanilla mobs and no panic.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UnafraidMind {
    idle: IdleGoals,
}

impl MobAi for UnafraidMind {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = None;

    fn rules(&self) -> &'static AiRules {
        &IDLE_RULES
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        &GOALS
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        _: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = UnafraidTurn {
            turn,
            idle: &mut self.idle,
            intents,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
    }

    fn tick<W, P>(&mut self, _: &Turn<'_, W, P>, _: &mut MobGoals, _: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
    }
}

struct UnafraidTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    idle: &'s mut IdleGoals,
    intents: &'s mut Intents,
}

impl<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> Goals for UnafraidTurn<'_, '_, '_, W, P> {
    fn can_start(&mut self, goal: usize) -> bool {
        idle_goal(goal).is_some_and(|idle| self.idle.can_start(idle, self.turn))
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        idle_goal(goal).is_some_and(|idle| self.idle.can_continue(idle, self.turn))
    }

    fn start(&mut self, goal: usize) {
        if let Some(idle) = idle_goal(goal) {
            self.idle.start(idle, self.turn, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        if let Some(idle) = idle_goal(goal) {
            self.idle.stop(idle, self.intents);
        }
    }

    fn tick(&mut self, goal: usize) {
        if let Some(idle) = idle_goal(goal) {
            self.idle.tick(idle, self.turn, self.intents);
        }
    }
}

fn idle_goal(goal: usize) -> Option<IdleGoal> {
    IDLE_GOALS.get(goal).copied()
}
