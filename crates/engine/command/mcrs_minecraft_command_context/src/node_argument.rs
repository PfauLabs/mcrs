use crate::command_set::CommandSet;
use crate::handler::Handler;
use crate::parse_world::{Fault, ParseWorld};
use bevy_ecs::component::ComponentId;
use bevy_ecs::world::World;
use mcrs_command::ArgumentSet;
use mcrs_command_graph::Suggests;
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::WireArgument;
use mcrs_minecraft_command_tree::{ArgumentParser, SuggestionType};
use mcrs_minecraft_keys::command_suggestion_type::ASK_SERVER;
use std::borrow::Cow;

pub type CheckFn<S> = fn(
    &PluginArgument<S>,
    &str,
    usize,
    &mut ParseWorld<'_, S>,
) -> Result<usize, SyntaxError<Fault<<S as CommandSet>::Error>>>;

pub struct PluginArgument<S: CommandSet> {
    pub native: S::Argument,
    pub values: ComponentId,
    pub index: usize,
    pub suggests: Suggests<Handler>,
    pub check: CheckFn<S>,
    pub is_installed: fn(&World, usize) -> bool,
}

impl<S: CommandSet> Clone for PluginArgument<S> {
    fn clone(&self) -> Self {
        Self {
            native: self.native.clone(),
            suggests: self.suggests.clone(),
            ..*self
        }
    }
}

impl<S: CommandSet> PartialEq for PluginArgument<S> {
    fn eq(&self, other: &Self) -> bool {
        (self.values, self.index) == (other.values, other.index)
    }
}

pub enum NodeArgument<S: CommandSet> {
    Native(S::Argument),
    Plugin(PluginArgument<S>),
}

impl<S: CommandSet> Clone for NodeArgument<S> {
    fn clone(&self) -> Self {
        match self {
            Self::Native(argument) => Self::Native(argument.clone()),
            Self::Plugin(argument) => Self::Plugin(argument.clone()),
        }
    }
}

impl<S: CommandSet> PartialEq for NodeArgument<S> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Native(a), Self::Native(b)) => a == b,
            (Self::Plugin(a), Self::Plugin(b)) => a == b,
            _ => false,
        }
    }
}

impl<S: CommandSet> NodeArgument<S> {
    pub fn native(&self) -> &S::Argument {
        match self {
            Self::Native(argument) => argument,
            Self::Plugin(argument) => &argument.native,
        }
    }

    pub fn plugin(&self) -> Option<&PluginArgument<S>> {
        match self {
            Self::Native(_) => None,
            Self::Plugin(argument) => Some(argument),
        }
    }

    pub fn suggests(&self) -> &Suggests<Handler> {
        self.plugin()
            .map_or(&Suggests::Type, |argument| &argument.suggests)
    }
}

impl<S: CommandSet> ArgumentSet<ParseWorld<'_, S>> for NodeArgument<S> {
    type Error = Fault<S::Error>;

    fn check(
        &self,
        input: &str,
        start: usize,
        world: &mut ParseWorld<'_, S>,
    ) -> Result<usize, SyntaxError<Fault<S::Error>>> {
        match self {
            Self::Native(argument) => world
                .with_source(|source| argument.check(input, start, source))
                .ok_or(SyntaxError::argument(Fault::Broken, start))?
                .map_err(|error| error.map(Fault::Native)),
            Self::Plugin(argument) => (argument.check)(argument, input, start, world),
        }
    }
}

impl<S: CommandSet> WireArgument for NodeArgument<S> {
    type WireError = <S::Argument as WireArgument>::WireError;

    fn wire(&self) -> Result<ArgumentParser<'static>, Self::WireError> {
        self.native().wire()
    }

    fn suggestion_type(&self) -> Option<SuggestionType<'static>> {
        match self.suggests() {
            Suggests::Type => self.native().suggestion_type(),
            Suggests::Strings(strings) => Some(SuggestionType::Literal(
                strings
                    .iter()
                    .map(|text| Cow::Owned(text.to_string()))
                    .collect(),
            )),
            Suggests::Source(_) => Some(SuggestionType::Key(ASK_SERVER)),
        }
    }

    fn is_signed(&self) -> bool {
        self.native().is_signed()
    }

    fn reads_rest(&self) -> bool {
        self.native().reads_rest()
    }
}
