use crate::GoalKey;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::OrderId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoalSpec {
    pub list: GoalList,
    pub priority: u8,
    pub flags: ControlFlags,
    pub interrupt: Interrupt,
    pub ticks: GoalTicks,
}

impl GoalSpec {
    #[must_use]
    pub const fn new(list: GoalList, priority: u8, flags: ControlFlags) -> Self {
        Self {
            list,
            priority,
            flags,
            interrupt: Interrupt::Permitted,
            ticks: GoalTicks::InEvaluations,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyedGoal {
    pub key: GoalKey,
    pub spec: GoalSpec,
}

impl KeyedGoal {
    #[must_use]
    pub const fn new(key: GoalKey, list: GoalList, priority: u8, flags: ControlFlags) -> Self {
        Self {
            key,
            spec: GoalSpec::new(list, priority, flags),
        }
    }

    #[must_use]
    pub const fn every_tick(mut self) -> Self {
        self.spec.ticks = GoalTicks::EveryTick;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GoalTicks {
    InEvaluations,
    EveryTick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interrupt {
    Permitted,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub(crate) struct GoalEntry {
    pub(crate) goal: KeyedGoal,
    pub(crate) body: GoalBody,
}

#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub(crate) enum GoalBody {
    Mind(usize),
    System {
        registration: u32,
        wish: Wish,
        order: Option<OrderId>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Wish {
    #[default]
    Idle,
    Run,
    Hold(EntityUuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GoalList {
    Target,
    Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Rank {
    list: GoalList,
    priority: u8,
    registration: Option<u32>,
}

impl GoalEntry {
    pub(crate) fn rank(&self) -> Rank {
        Rank {
            list: self.goal.spec.list,
            priority: self.goal.spec.priority,
            registration: match self.body {
                GoalBody::Mind(_) => None,
                GoalBody::System { registration, .. } => Some(registration),
            },
        }
    }

    pub(crate) fn is_of_mind(&self) -> bool {
        matches!(self.body, GoalBody::Mind(_))
    }

    pub(crate) fn is_of_system(&self, key: GoalKey) -> bool {
        !self.is_of_mind() && self.goal.key == key
    }
}
