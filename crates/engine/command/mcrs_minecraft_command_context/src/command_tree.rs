use crate::command_set::CommandSet;
use crate::handler::Handler;
use crate::node_argument::NodeArgument;
use bevy_ecs::resource::Resource;
use mcrs_command_graph::Graph;
use mcrs_minecraft_command::PermissionCheck;

#[derive(Resource)]
pub struct CommandTree<S: CommandSet> {
    graph: SetGraph<S>,
}

pub type SetGraph<S> = Graph<NodeArgument<S>, PermissionCheck, Handler>;

impl<S: CommandSet> CommandTree<S> {
    pub fn new(graph: SetGraph<S>) -> Self {
        Self { graph }
    }

    pub fn graph(&self) -> &SetGraph<S> {
        &self.graph
    }
}
