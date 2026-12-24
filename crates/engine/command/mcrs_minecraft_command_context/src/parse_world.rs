use crate::command_set::{CommandSet, SetLookup};
use crate::source_context::SourceContext;
use bevy_ecs::prelude::World;
use bevy_ecs::system::SystemState;
use mcrs_command_graph::{Contains, Requirement};
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::{ErrorText, PermissionCheck, Source};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_text::Text;

pub(crate) type SourceReader<S> = SystemState<SourceContext<'static, 'static, S>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault<E> {
    Native(E),
    Refused(usize),
    Broken,
}

struct Shown<'f, E> {
    fault: Fault<E>,
    refusals: &'f [Text],
}

impl<E: ErrorText> ErrorText for Shown<'_, E> {
    fn text(&self, input: &str) -> Text {
        let refusal = match &self.fault {
            Fault::Native(error) => return error.text(input),
            Fault::Refused(index) => self.refusals.get(*index),
            Fault::Broken => None,
        };
        refusal
            .cloned()
            .unwrap_or_else(|| Text::translate("command.failed", vec![]))
    }
}

pub struct ParseWorld<'x, S: CommandSet> {
    world: &'x mut World,
    reader: &'x mut SourceReader<S>,
    source: &'x SourceState,
    refusals: Vec<Text>,
}

impl<'x, S: CommandSet> ParseWorld<'x, S> {
    pub(crate) fn new(
        world: &'x mut World,
        reader: &'x mut SourceReader<S>,
        source: &'x SourceState,
    ) -> Self {
        Self {
            world,
            reader,
            source,
            refusals: Vec::new(),
        }
    }

    pub fn world(&mut self) -> &mut World {
        self.world
    }

    pub fn source(&self) -> &'x SourceState {
        self.source
    }

    pub fn with_source<O>(
        &mut self,
        read: impl FnOnce(&mut Source<'_, SetLookup<'_, '_, S>>) -> O,
    ) -> Option<O> {
        let context = self
            .reader
            .get(self.world)
            .inspect_err(|error| tracing::error!("the arguments cannot be read: {error}"))
            .ok()?;
        let mut source = context.source(self.source).ok()?;
        Some(read(&mut source))
    }

    pub fn refuse(&mut self, text: Text) -> Fault<S::Error> {
        self.refusals.push(text);
        Fault::Refused(self.refusals.len() - 1)
    }

    pub fn shown(
        &self,
        error: SyntaxError<Fault<S::Error>>,
    ) -> SyntaxError<impl ErrorText + use<'_, S>> {
        error.map(|fault| Shown {
            fault,
            refusals: &self.refusals,
        })
    }
}

impl<S: CommandSet> Requirement<ParseWorld<'_, S>> for PermissionCheck {
    fn test(&self, world: &ParseWorld<'_, S>) -> bool {
        self.passes(world.source.level)
    }
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a native argument type of this command set",
    label = "not a native argument type",
    note = "for a type of a plugin, write `impl CustomArgument for {Self}` with a native type of this command set"
)]
pub trait Native<S: CommandSet>: ArgumentType + Into<S::Argument> + 'static {
    fn stored(argument: &S::Argument) -> Option<&Self>;

    fn parse_in<'a>(
        &self,
        reader: &mut Reader<'a>,
        world: &mut ParseWorld<'_, S>,
    ) -> Result<Self::Value<'a>, SyntaxError<Fault<S::Error>>>;
}

impl<S, A> Native<S> for A
where
    S: CommandSet<Argument: Contains<A>, Error: From<A::Error>>,
    A: Into<S::Argument> + 'static,
    A: for<'a, 'w, 's> Argument<Source<'a, SetLookup<'w, 's, S>>>,
{
    fn stored(argument: &S::Argument) -> Option<&Self> {
        argument.get()
    }

    fn parse_in<'a>(
        &self,
        reader: &mut Reader<'a>,
        world: &mut ParseWorld<'_, S>,
    ) -> Result<A::Value<'a>, SyntaxError<Fault<S::Error>>> {
        let start = reader.cursor();
        world
            .with_source(|source| self.parse(reader, source))
            .ok_or(SyntaxError::argument(Fault::Broken, start))?
            .map_err(|error| error.map(|error| Fault::Native(error.into())))
    }
}
