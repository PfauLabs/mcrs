use crate::command_failure::CommandFailure;
use crate::command_set::{CommandSet, SetLookup};
use crate::command_targets::CommandTargets;
use crate::command_tree::CommandTree;
use crate::invocation::Invocation;
use crate::running_command::RunningCommand;
use crate::source_context::SourceContext;
use bevy_ecs::prelude::Res;
use bevy_ecs::system::SystemParam;
use mcrs_command_graph::{ArgumentHandle, Contains, Node, NodeId};
use mcrs_command_reader::{Argument, Reader};
use mcrs_minecraft_command::Source;
use mcrs_minecraft_engine_channel::SourceState;

#[derive(SystemParam)]
pub struct CommandContext<'w, 's, S: CommandSet> {
    tree: Res<'w, CommandTree<S>>,
    running: Res<'w, RunningCommand>,
    reader: SourceContext<'w, 's, S>,
}

impl<'w, 's, S: CommandSet> CommandContext<'w, 's, S> {
    pub fn source(
        &self,
        state: &SourceState,
    ) -> Result<Source<'_, SetLookup<'w, 's, S>>, CommandFailure> {
        self.reader.source(state)
    }

    pub fn lookup(&self) -> &SetLookup<'w, 's, S> {
        &self.reader.lookup
    }

    pub fn targets(&self) -> &CommandTargets {
        &self.reader.targets
    }

    pub fn line(&self) -> &str {
        &self.running.line
    }

    pub fn arg<'a, T>(
        &'a self,
        call: &Invocation,
        arg: ArgumentHandle<T>,
    ) -> Result<T::Value<'a>, CommandFailure>
    where
        S::Argument: Contains<T>,
        T: Argument<Source<'a, SetLookup<'w, 's, S>>>,
        S::Error: From<T::Error>,
    {
        self.opt(call, arg)?.ok_or_else(CommandFailure::failed)
    }

    pub fn opt<'a, T>(
        &'a self,
        call: &Invocation,
        arg: ArgumentHandle<T>,
    ) -> Result<Option<T::Value<'a>>, CommandFailure>
    where
        S::Argument: Contains<T>,
        T: Argument<Source<'a, SetLookup<'w, 's, S>>>,
        S::Error: From<T::Error>,
    {
        let Some(span) = self.running.chain.span(call.stage, arg.node()) else {
            return Ok(None);
        };
        self.read(span.start, call, arg.node()).map(Some)
    }

    fn read<'a, T>(
        &'a self,
        start: usize,
        call: &Invocation,
        node: NodeId,
    ) -> Result<T::Value<'a>, CommandFailure>
    where
        S::Argument: Contains<T>,
        T: Argument<Source<'a, SetLookup<'w, 's, S>>>,
        S::Error: From<T::Error>,
    {
        let line = self.line();
        let source = self.source(&call.source)?;
        let argument = self.tree.graph().node(node).and_then(Node::argument);
        let argument: &T = argument
            .and_then(|argument| argument.native().get())
            .ok_or_else(CommandFailure::failed)?;
        argument
            .parse(&mut Reader::at(line, start), &source)
            .map_err(|error| {
                let error = error.map_into::<S::Error>();
                CommandFailure(mcrs_minecraft_command::error_message(line, &error))
            })
    }
}
