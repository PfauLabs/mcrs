use core::hash::Hash;
use core::hash::Hasher;
use core::marker::PhantomData;
use glam::DVec3;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_goals::GoalList;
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
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::Panic;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pathfind::PathFlags;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_vanilla_mob_goals::IDLE_RULES;
use mcrs_minecraft_vanilla_mob_goals::IdleGoal;
use mcrs_minecraft_vanilla_mob_goals::IdleGoals;
use mcrs_minecraft_vanilla_mob_goals::PANIC as PANIC_GOAL;
use mcrs_minecraft_vanilla_mob_goals::WalkValue;
use mcrs_minecraft_vanilla_mob_goals::float_goal;
use mcrs_minecraft_vanilla_mob_goals::float_tick;
use mcrs_minecraft_vanilla_mob_goals::panic_destination;
use mcrs_minecraft_vanilla_mob_goals::panic_record_fresh;
use mcrs_minecraft_vanilla_mob_goals::should_float;
use mcrs_minecraft_vanilla_mob_goals::walk_to;

pub(crate) const LAND_ANIMAL: [(PathType, f32); 2] =
    [(PathType::Fire, -1.0), (PathType::FireInNeighbor, 16.0)];

pub(crate) fn land_animal_path_costs() -> MalusTable {
    MalusTable::new(LAND_ANIMAL)
}

pub(crate) const AFLOAT_PATH_FLAGS: PathFlags =
    PathFlags::PASS_DOORS.union(PathFlags::WATER_SURFACE);

pub(crate) const FARM_ANIMAL: Habit = Habit::grazing(WalkValue::PreferGrass);

pub(crate) const MOOSHROOM: Habit = Habit::grazing(WalkValue::PreferMycelium);

#[derive(Debug, PartialEq)]
pub(crate) struct Habit {
    pub(crate) walk: WalkValue,
    pub(crate) goals: [KeyedGoal; 5],
    pub(crate) idle_goals: [IdleGoal; 3],
}

impl Habit {
    const fn grazing(walk: WalkValue) -> Self {
        let idle_goals = [
            IdleGoal::Stroll { speed: 1.0, walk },
            IdleGoal::LookAtPlayer { range: 6.0 },
            IdleGoal::LookAround,
        ];
        Self {
            walk,
            goals: [
                float_goal(0),
                KeyedGoal::new(PANIC_GOAL, GoalList::Action, 1, ControlFlags::MOVE),
                idle_goals[0].keyed(6),
                idle_goals[1].keyed(7),
                idle_goals[2].keyed(8),
            ],
            idle_goals,
        }
    }
}

const FLOAT: usize = 0;
const PANIC: usize = 1;
const IDLE: usize = 2;

pub(crate) trait PanicCauses:
    Clone + Copy + core::fmt::Debug + PartialEq + Send + Sync + 'static
{
    const TAG: TagKey<'static, DamageType>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EachPanicCause;

impl PanicCauses for EachPanicCause {
    const TAG: TagKey<'static, DamageType> = PANIC_CAUSES;
}

pub type FarmAnimalGoals = PanickingGoals<EachPanicCause>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanickingGoals<C> {
    pub panic_speed: f32,
    habit: &'static Habit,
    idle: IdleGoals,
    causes: PhantomData<C>,
}

impl FarmAnimalGoals {
    #[must_use]
    pub fn new(panic_speed: f32) -> Self {
        Self::with_habit(panic_speed, &FARM_ANIMAL)
    }
}

impl<C> PanickingGoals<C> {
    pub(crate) fn with_habit(panic_speed: f32, habit: &'static Habit) -> Self {
        Self {
            panic_speed,
            habit,
            idle: IdleGoals::default(),
            causes: PhantomData,
        }
    }
}

impl<C> Hash for PanickingGoals<C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.panic_speed.to_bits().hash(state);
        self.idle.hash(state);
    }
}

impl<C: PanicCauses> MobAi for PanickingGoals<C> {
    const PANIC_CAUSES: Option<TagKey<'static, DamageType>> = Some(C::TAG);

    fn rules(&self) -> &'static AiRules {
        &IDLE_RULES
    }

    fn goals(&self) -> &'static [KeyedGoal] {
        &self.habit.goals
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
        intents.panic = Some(if goals.is_running(PANIC_GOAL) {
            Panic::Panicking
        } else {
            Panic::Calm
        });
    }

    fn tick<W, P>(&mut self, turn: &Turn<'_, W, P>, goals: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + TargetCandidates + ?Sized,
        P: PlayerRows + ?Sized,
    {
        goals.tick_between_evaluations(&mut self.turn(turn, intents));
    }
}

impl<C> PanickingGoals<C> {
    fn turn<'s, 't, 'a, W: ?Sized, P: ?Sized>(
        &'s mut self,
        turn: &'t Turn<'a, W, P>,
        intents: &'s mut Intents,
    ) -> PanickingTurn<'s, 't, 'a, W, P> {
        PanickingTurn {
            panic_speed: self.panic_speed,
            turn,
            habit: self.habit,
            idle: &mut self.idle,
            intents,
            destination: None,
        }
    }
}

struct PanickingTurn<'s, 't, 'a, W: ?Sized, P: ?Sized> {
    turn: &'t Turn<'a, W, P>,
    habit: &'static Habit,
    idle: &'s mut IdleGoals,
    intents: &'s mut Intents,
    destination: Option<DVec3>,
    panic_speed: f32,
}

impl<W: ?Sized, P: ?Sized> PanickingTurn<'_, '_, '_, W, P> {
    fn idle_goal(&self, goal: usize) -> Option<IdleGoal> {
        goal.checked_sub(IDLE)
            .and_then(|at| self.habit.idle_goals.get(at).copied())
    }
}

impl<W: GoalWorld + ?Sized, P: PlayerRows + ?Sized> Goals for PanickingTurn<'_, '_, '_, W, P> {
    fn can_start(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if goal == FLOAT {
            return should_float(turn.view);
        }
        if goal == PANIC {
            self.destination = panic_record_fresh(turn.view, turn.tick)
                .then(|| panic_destination(turn, self.habit.walk))
                .flatten();
            return self.destination.is_some();
        }
        self.idle_goal(goal)
            .is_some_and(|idle| self.idle.can_start(idle, turn))
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        let turn = self.turn;
        if goal == FLOAT {
            return should_float(turn.view);
        }
        if goal == PANIC {
            return turn.view.path == Progress::Running;
        }
        self.idle_goal(goal)
            .is_some_and(|idle| self.idle.can_continue(idle, turn))
    }

    fn start(&mut self, goal: usize) {
        let turn = self.turn;
        if goal == PANIC {
            if let Some(destination) = self.destination.take() {
                walk_to(self.intents, destination, self.panic_speed);
            }
        } else if let Some(idle) = self.idle_goal(goal) {
            self.idle.start(idle, turn, self.intents);
        }
    }

    fn stop(&mut self, goal: usize) {
        if let Some(idle) = self.idle_goal(goal) {
            self.idle.stop(idle, self.intents);
        }
    }

    fn tick(&mut self, goal: usize) {
        if goal == FLOAT {
            float_tick(self.turn, self.intents);
        } else if let Some(idle) = self.idle_goal(goal) {
            self.idle.tick(idle, self.turn, self.intents);
        }
    }
}
