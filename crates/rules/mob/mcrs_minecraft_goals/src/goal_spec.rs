use crate::GoalKey;
use mcrs_minecraft_mob_view::ControlFlags;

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

impl AsRef<GoalSpec> for GoalSpec {
    fn as_ref(&self) -> &GoalSpec {
        self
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
