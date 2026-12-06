use crate::command_level::CommandLevel;
use crate::source::Source;
use mcrs_command_graph::Requirement;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PermissionCheck {
    #[default]
    AlwaysPass,
    Require(CommandLevel),
}

impl PermissionCheck {
    pub const fn is_restricted(&self) -> bool {
        matches!(self, PermissionCheck::Require(_))
    }

    pub fn passes(&self, level: CommandLevel) -> bool {
        match *self {
            PermissionCheck::AlwaysPass => true,
            PermissionCheck::Require(required) => level >= required,
        }
    }
}

impl<L> Requirement<Source<'_, L>> for PermissionCheck {
    fn test(&self, source: &Source<'_, L>) -> bool {
        self.passes(source.level)
    }
}
