use crate::command_failure::CommandFailure;
use crate::command_set::{CommandSet, SetLookup};
use crate::command_targets::CommandTargets;
use crate::command_tree::CommandTree;
use crate::invocation::Invocation;
use crate::running_command::RunningCommand;
use bevy_ecs::prelude::Res;
use bevy_ecs::system::{StaticSystemParam, SystemParam};
use mcrs_command_graph::{ArgumentHandle, Contains, Node, NodeId};
use mcrs_command_reader::{Argument, Reader};
use mcrs_minecraft_command::Source;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_pose::Pose;

#[derive(SystemParam)]
pub struct CommandContext<'w, 's, S: CommandSet> {
    tree: Res<'w, CommandTree<S>>,
    running: Res<'w, RunningCommand>,
    targets: Res<'w, CommandTargets>,
    lookup: StaticSystemParam<'w, 's, <S as CommandSet>::Lookup>,
}

impl<'w, 's, S: CommandSet> CommandContext<'w, 's, S> {
    pub fn source(
        &self,
        state: &SourceState,
    ) -> Result<Source<'_, SetLookup<'w, 's, S>>, CommandFailure> {
        let Some(dimension) = self.targets.dimensions.index_of(state.dimension) else {
            tracing::error!(dimension = ?state.dimension, "a command source names no running dimension");
            return Err(CommandFailure::failed());
        };
        let eye_height = state
            .player
            .and_then(|player| self.targets.players.get(player))
            .map_or(Pose::Standing.player_dimensions().eye_height, |entry| {
                entry.dimensions.eye_height
            });
        Ok(Source {
            position: state.position,
            yaw: state.yaw,
            pitch: state.pitch,
            anchor: state.anchor,
            eye_height: Some(f64::from(eye_height)),
            dimension,
            ..Source::new(state.level, self.lookup())
        })
    }

    pub fn lookup(&self) -> &SetLookup<'w, 's, S> {
        &self.lookup
    }

    pub fn targets(&self) -> &CommandTargets {
        &self.targets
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
        self.read(self.line(), span.start, call, arg.node())
            .map(Some)
    }

    pub fn last_in_pass<'l, T>(
        &self,
        running: &'l RunningCommand,
        call: &Invocation,
        node: NodeId,
    ) -> Result<Option<T::Value<'l>>, CommandFailure>
    where
        S::Argument: Contains<T>,
        T: for<'a> Argument<Source<'a, SetLookup<'w, 's, S>>>,
        S::Error: From<T::Error>,
    {
        let Some(span) = running.chain.last_in_pass(call.stage, node) else {
            return Ok(None);
        };
        self.read(&running.line, span.start, call, node).map(Some)
    }

    fn read<'a, 'l, T>(
        &'a self,
        line: &'l str,
        start: usize,
        call: &Invocation,
        node: NodeId,
    ) -> Result<T::Value<'l>, CommandFailure>
    where
        S::Argument: Contains<T>,
        T: Argument<Source<'a, SetLookup<'w, 's, S>>>,
        S::Error: From<T::Error>,
    {
        let source = self.source(&call.source)?;
        let argument = self.tree.graph().node(node).and_then(Node::argument);
        let argument: &T = argument
            .and_then(Contains::get)
            .ok_or_else(CommandFailure::failed)?;
        argument
            .parse(&mut Reader::at(line, start), &source)
            .map_err(|error| {
                let error = error.map_into::<S::Error>();
                CommandFailure(mcrs_minecraft_command::error_message(line, &error))
            })
    }
}
