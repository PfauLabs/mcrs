use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::AiScratch;
use mcrs_minecraft_mob_ai::AngerDuration;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::HurtAlert;
use mcrs_minecraft_mob_ai::HurtByTarget;
use mcrs_minecraft_mob_ai::Keep;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::NearestTarget;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::ResetAnger;
use mcrs_minecraft_mob_ai::Sight;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_ai::TargetCondition;
use mcrs_minecraft_mob_ai::TargetSlot;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_vanilla_mob_goals::ANGRY_PLAYER_TARGET;
use mcrs_minecraft_vanilla_mob_goals::ANGRY_PLAYER_WAIT;
use mcrs_minecraft_vanilla_mob_goals::HURT_BY_TARGET;
use mcrs_minecraft_vanilla_mob_goals::IDLE_RULES;
use mcrs_minecraft_vanilla_mob_goals::IdleGoal;
use mcrs_minecraft_vanilla_mob_goals::IdleGoals;
use mcrs_minecraft_vanilla_mob_goals::PREY_TARGET;
use mcrs_minecraft_vanilla_mob_goals::PREY_WAIT;
use mcrs_minecraft_vanilla_mob_goals::RESET_UNIVERSAL_ANGER;
use mcrs_minecraft_vanilla_mob_goals::SKELETON_TARGET;
use mcrs_minecraft_vanilla_mob_goals::SKELETON_WAIT;
use mcrs_minecraft_vanilla_mob_goals::WalkValue;
use mcrs_minecraft_vanilla_mob_goals::float_goal;
use mcrs_minecraft_vanilla_mob_goals::float_tick;
use mcrs_minecraft_vanilla_mob_goals::should_float;

const IDLE_GOALS: [IdleGoal; 3] = [
    IdleGoal::Stroll {
        speed: 1.0,
        walk: WalkValue::PreferGrass,
    },
    IdleGoal::LookAtPlayer { range: 8.0 },
    IdleGoal::LookAround,
];

const WOLF_GOALS: [KeyedGoal; 9] = [
    KeyedGoal::new(HURT_BY_TARGET, GoalList::Target, 3, ControlFlags::TARGET),
    KeyedGoal::new(
        ANGRY_PLAYER_TARGET,
        GoalList::Target,
        4,
        ControlFlags::TARGET,
    ),
    KeyedGoal::new(PREY_TARGET, GoalList::Target, 5, ControlFlags::TARGET),
    KeyedGoal::new(SKELETON_TARGET, GoalList::Target, 7, ControlFlags::TARGET),
    KeyedGoal::new(
        RESET_UNIVERSAL_ANGER,
        GoalList::Target,
        8,
        ControlFlags::NONE,
    ),
    float_goal(1),
    IDLE_GOALS[0].keyed(8),
    IDLE_GOALS[1].keyed(10),
    IDLE_GOALS[2].keyed(10),
];

const TARGETS: usize = 5;
const FLOAT: usize = TARGETS;
const IDLE: usize = FLOAT + 1;

const TARGET_INTERVAL: u32 = 10;
const ANGER: AngerDuration = AngerDuration {
    shortest: 400,
    longest: 780,
};

const PREY_TYPES: &[EntityType] = &[EntityType::Sheep, EntityType::Rabbit, EntityType::Fox];
const SKELETON_TYPES: &[EntityType] = &[
    EntityType::Skeleton,
    EntityType::Stray,
    EntityType::WitherSkeleton,
    EntityType::Bogged,
    EntityType::Parched,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WolfGoals {
    targets: [TargetSlot; TARGETS],
    idle: IdleGoals,
}

impl Default for WolfGoals {
    fn default() -> Self {
        let nearest = |targets, condition, keep, gate| {
            TargetSlot::Nearest(NearestTarget::new(
                targets,
                condition,
                TARGET_INTERVAL,
                keep,
                gate,
            ))
        };
        Self {
            targets: [
                TargetSlot::HurtBy(HurtByTarget::default(), HurtAlert::Others),
                nearest(
                    &[EntityType::Player],
                    TargetCondition::AngryAt,
                    Keep::Unseen(Sight::Required),
                    ANGRY_PLAYER_WAIT,
                ),
                nearest(
                    PREY_TYPES,
                    TargetCondition::Any,
                    Keep::WhileAttackableAndSeen,
                    PREY_WAIT,
                ),
                nearest(
                    SKELETON_TYPES,
                    TargetCondition::Any,
                    Keep::Unseen(Sight::Ignored),
                    SKELETON_WAIT,
                ),
                TargetSlot::ResetAnger(ResetAnger::new(HurtAlert::Others)),
            ],
            idle: IdleGoals::default(),
        }
    }
}

impl MobAi for WolfGoals {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(PANIC_CAUSES);

    fn rules(&self) -> &'static AiRules {
        &IDLE_RULES
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        &WOLF_GOALS
    }

    fn anger(&self) -> Option<AngerDuration> {
        Some(ANGER)
    }

    fn evaluate<W, P>(
        &mut self,
        turn: &Turn<'_, W, P>,
        goals: &mut MobGoals,
        intents: &mut Intents,
        scratch: &mut AiScratch,
    ) where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = WolfTurn {
            turn,
            goals: self,
            intents,
            scratch,
        };
        goals.evaluate(&mut mind, turn.view.disabled);
    }

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let mut mind = WolfTurn {
            turn,
            goals: self,
            intents,
            scratch: &mut AiScratch::default(),
        };
        goals.tick_between_evaluations(&mut mind);
    }
}

struct WolfTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    goals: &'s mut WolfGoals,
    intents: &'s mut Intents,
    scratch: &'s mut AiScratch,
}

impl<W, P> WolfTurn<'_, '_, '_, W, P>
where
    W: GoalWorld + TargetCandidates + ?Sized,
    P: PlayerRows + ?Sized,
{
    fn idle_goal(goal: usize) -> Option<IdleGoal> {
        goal.checked_sub(IDLE)
            .and_then(|at| IDLE_GOALS.get(at).copied())
    }
}

impl<W, P> Goals for WolfTurn<'_, '_, '_, W, P>
where
    W: GoalWorld + TargetCandidates + ?Sized,
    P: PlayerRows + ?Sized,
{
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            return slot.can_start(turn, self.scratch);
        }
        if goal == FLOAT {
            return should_float(turn.view);
        }
        Self::idle_goal(goal).is_some_and(|idle| self.goals.idle.can_start(idle, turn))
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            return slot.can_continue(turn);
        }
        if goal == FLOAT {
            return should_float(turn.view);
        }
        Self::idle_goal(goal).is_some_and(|idle| self.goals.idle.can_continue(idle, turn))
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            slot.start(turn, self.intents);
        } else if let Some(idle) = Self::idle_goal(goal) {
            self.goals.idle.start(idle, turn, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        let turn = self.turn;
        if let Some(slot) = self.goals.targets.get_mut(goal) {
            slot.stop(turn, self.intents);
        } else if let Some(idle) = Self::idle_goal(goal) {
            self.goals.idle.stop(idle, self.intents);
        }
    }

    fn tick(&mut self, goal: usize) {
        if goal == FLOAT {
            float_tick(self.turn, self.intents);
        } else if let Some(idle) = Self::idle_goal(goal) {
            self.goals.idle.tick(idle, self.turn, self.intents);
        }
    }
}
