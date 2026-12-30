use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_vanilla_mob_goals::FLOAT;
use mcrs_minecraft_vanilla_mob_goals::IDLE_RULES;
use mcrs_minecraft_vanilla_mob_goals::IdleGoal;
use mcrs_minecraft_vanilla_mob_goals::IdleGoals;
use mcrs_minecraft_vanilla_mob_goals::WalkValue;
use mcrs_minecraft_vanilla_mob_goals::float_goal;
use mcrs_minecraft_vanilla_mob_goals::float_tick;
use mcrs_minecraft_vanilla_mob_goals::should_float;

const MONSTER_IDLE_GOALS: [IdleGoal; 3] = [
    IdleGoal::Stroll {
        speed: 0.8,
        walk: WalkValue::NoPreference,
    },
    IdleGoal::LookAtPlayer { range: 8.0 },
    IdleGoal::LookAround,
];

const MONSTER_GOALS: [KeyedGoal; 4] = [
    float_goal(1),
    MONSTER_IDLE_GOALS[0].keyed(5),
    MONSTER_IDLE_GOALS[1].keyed(6),
    MONSTER_IDLE_GOALS[2].keyed(6),
];

const IRON_GOLEM_IDLE_GOALS: [IdleGoal; 2] =
    [IdleGoal::LookAtPlayer { range: 6.0 }, IdleGoal::LookAround];

const IRON_GOLEM_GOALS: [KeyedGoal; 2] = [
    IRON_GOLEM_IDLE_GOALS[0].keyed(7),
    IRON_GOLEM_IDLE_GOALS[1].keyed(8),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IdleMobGoals {
    goals: &'static [KeyedGoal],
    idle_goals: &'static [IdleGoal],
    idle: IdleGoals,
}

impl IdleMobGoals {
    #[must_use]
    pub(crate) fn monster() -> Self {
        Self {
            goals: &MONSTER_GOALS,
            idle_goals: &MONSTER_IDLE_GOALS,
            idle: IdleGoals::default(),
        }
    }

    #[must_use]
    pub(crate) fn iron_golem() -> Self {
        Self {
            goals: &IRON_GOLEM_GOALS,
            idle_goals: &IRON_GOLEM_IDLE_GOALS,
            idle: IdleGoals::default(),
        }
    }

    fn turn<'s, 't, 'a, W: ?Sized, P: ?Sized>(
        &'s mut self,
        turn: &'t Turn<'a, W, P>,
        intents: &'s mut Intents,
    ) -> IdleMobTurn<'s, 't, 'a, W, P> {
        IdleMobTurn {
            turn,
            mind: self,
            intents,
        }
    }
}

impl MobAi for IdleMobGoals {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = None;

    fn rules(&self) -> &'static AiRules {
        &IDLE_RULES
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        self.goals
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
        goals.evaluate(&mut self.turn(turn, intents), turn.view.disabled);
    }

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        goals.tick_between_evaluations(&mut self.turn(turn, intents));
    }
}

struct IdleMobTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    mind: &'s mut IdleMobGoals,
    intents: &'s mut Intents,
}

impl<W: ?Sized, P: ?Sized> IdleMobTurn<'_, '_, '_, W, P> {
    fn floats(&self, goal: usize) -> bool {
        self.mind
            .goals
            .get(goal)
            .is_some_and(|keyed| keyed.key == FLOAT)
    }

    fn idle_goal(&self, goal: usize) -> Option<IdleGoal> {
        let first = self
            .mind
            .goals
            .len()
            .checked_sub(self.mind.idle_goals.len())?;
        self.mind.idle_goals.get(goal.checked_sub(first)?).copied()
    }
}

impl<'a, W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> IdleMobTurn<'_, '_, 'a, W, P> {
    fn holds(
        &mut self,
        goal: usize,
        idle_condition: impl FnOnce(&mut IdleGoals, IdleGoal, &Turn<'a, W, P>) -> bool,
    ) -> bool {
        let turn = self.turn;
        if self.floats(goal) {
            return should_float(turn.view);
        }
        self.idle_goal(goal)
            .is_some_and(|idle| idle_condition(&mut self.mind.idle, idle, turn))
    }
}

impl<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> Goals for IdleMobTurn<'_, '_, '_, W, P> {
    fn can_start(&mut self, goal: usize) -> bool {
        self.holds(goal, IdleGoals::can_start)
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        self.holds(goal, IdleGoals::can_continue)
    }

    fn start(&mut self, goal: usize) {
        if let Some(idle) = self.idle_goal(goal) {
            self.mind.idle.start(idle, self.turn, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        if let Some(idle) = self.idle_goal(goal) {
            self.mind.idle.stop(idle, self.intents);
        }
    }

    fn tick(&mut self, goal: usize) {
        if self.floats(goal) {
            float_tick(self.turn, self.intents);
        } else if let Some(idle) = self.idle_goal(goal) {
            self.mind.idle.tick(idle, self.turn, self.intents);
        }
    }
}
