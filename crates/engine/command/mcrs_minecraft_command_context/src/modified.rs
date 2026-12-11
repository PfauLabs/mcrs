use crate::command_failure::CommandFailure;
use mcrs_minecraft_engine_channel::SourceState;

#[derive(Clone, Debug, PartialEq)]
pub enum Modified {
    None,
    One(SourceState),
    Forked,
}

pub type ModifyResult = Result<Modified, CommandFailure>;
