use crate::load::NotLoaded;
use core::fmt;
use mcrs_minecraft_text::{Text, TranslateArg};

pub type CommandResult = Result<i32, CommandFailure>;

#[derive(Clone, Debug, PartialEq)]
pub struct CommandFailure(pub Text);

impl fmt::Display for CommandFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for CommandFailure {}

impl From<NotLoaded> for CommandFailure {
    fn from(_: NotLoaded) -> Self {
        Self::failed()
    }
}

impl CommandFailure {
    pub fn translate(key: &'static str, with: Vec<TranslateArg>) -> Self {
        Self(Text::translate_args(key, with))
    }

    pub fn failed() -> Self {
        Self::translate("command.failed", vec![])
    }

    pub fn text(self) -> Text {
        mcrs_minecraft_command::failure_line(self.0)
    }
}
