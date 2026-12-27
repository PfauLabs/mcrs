use crate::GoalKey;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::OrderId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoalSpec {
    pub priority: u8,
    pub flags: ControlFlags,
    pub interrupt: Interrupt,
}

impl GoalSpec {
    #[must_use]
    pub const fn new(priority: u8, flags: ControlFlags) -> Self {
        Self {
            priority,
            flags,
            interrupt: Interrupt::Permitted,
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
    pub const fn new(key: GoalKey, priority: u8, flags: ControlFlags) -> Self {
        Self {
            key,
            spec: GoalSpec::new(priority, flags),
        }
    }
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
        wanted: bool,
        order: Option<OrderId>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum GoalList {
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
            list: self.list(),
            priority: self.goal.spec.priority,
            registration: match self.body {
                GoalBody::Mind(_) => None,
                GoalBody::System { registration, .. } => Some(registration),
            },
        }
    }

    pub(crate) fn list(&self) -> GoalList {
        if self.goal.spec.flags.contains(ControlFlags::TARGET) {
            GoalList::Target
        } else {
            GoalList::Action
        }
    }

    pub(crate) fn is_of_mind(&self) -> bool {
        matches!(self.body, GoalBody::Mind(_))
    }

    pub(crate) fn is_of_system(&self, key: GoalKey) -> bool {
        !self.is_of_mind() && self.goal.key == key
    }
}
