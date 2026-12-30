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
use mcrs_minecraft_vanilla_mob_goals::IdleSettings;
use mcrs_minecraft_vanilla_mob_goals::WalkValue;
use mcrs_minecraft_vanilla_mob_goals::float_goal;
use mcrs_minecraft_vanilla_mob_goals::float_tick;
use mcrs_minecraft_vanilla_mob_goals::should_float;

const HUNTER_GOALS: [KeyedGoal; 4] = [
    float_goal(1),
    IdleGoal::Stroll.keyed(5),
    IdleGoal::LookAtPlayer.keyed(6),
    IdleGoal::LookAround.keyed(6),
];

const HUNTER_SETTINGS: IdleSettings = IdleSettings {
    look_range: 8.0,
    stroll_speed: 0.8,
    walk: WalkValue::Even,
};

const IRON_GOLEM_GOALS: [KeyedGoal; 2] = [
    IdleGoal::LookAtPlayer.keyed(7),
    IdleGoal::LookAround.keyed(8),
];

const IRON_GOLEM_SETTINGS: IdleSettings = IdleSettings {
    look_range: 6.0,
    stroll_speed: 1.0,
    walk: WalkValue::Even,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IdleMobGoals {
    goals: &'static [KeyedGoal],
    settings: IdleSettings,
    idle: IdleGoals,
}

impl IdleMobGoals {
    #[must_use]
    pub(crate) fn hunter() -> Self {
        Self {
            goals: &HUNTER_GOALS,
            settings: HUNTER_SETTINGS,
            idle: IdleGoals::default(),
        }
    }

    #[must_use]
    pub(crate) fn iron_golem() -> Self {
        Self {
            goals: &IRON_GOLEM_GOALS,
            settings: IRON_GOLEM_SETTINGS,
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
        self.mind
            .goals
            .get(goal)
            .and_then(|keyed| IdleGoal::named(keyed.key))
    }
}

impl<'a, W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> IdleMobTurn<'_, '_, 'a, W, P> {
    fn holds(
        &mut self,
        goal: usize,
        idle_condition: impl FnOnce(&mut IdleGoals, IdleGoal, &Turn<'a, W, P>, IdleSettings) -> bool,
    ) -> bool {
        let turn = self.turn;
        if self.floats(goal) {
            return should_float(turn.view);
        }
        let settings = self.mind.settings;
        self.idle_goal(goal)
            .is_some_and(|idle| idle_condition(&mut self.mind.idle, idle, turn, settings))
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
            let settings = self.mind.settings;
            self.mind
                .idle
                .start(idle, self.turn, self.intents, settings);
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
