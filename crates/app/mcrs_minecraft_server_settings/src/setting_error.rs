use alloc::string::String;
use core::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingError {
    pub name: &'static str,
    pub problem: SettingProblem,
    pub outcome: SettingOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingProblem {
    Unreadable {
        value: String,
        expected: &'static str,
    },
    Conflict(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingOutcome {
    KeepsDefault,
    StopsStart,
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MCRS_{}", self.name)?;
        match &self.problem {
            SettingProblem::Unreadable { value, expected } => {
                write!(f, "={value:?} is not {expected}")?;
            }
            SettingProblem::Conflict(conflict) => write!(f, " {conflict}")?,
        }
        f.write_str(match self.outcome {
            SettingOutcome::KeepsDefault => "; keeping the default",
            SettingOutcome::StopsStart => "; the server does not start",
        })
    }
}

impl core::error::Error for SettingError {}
