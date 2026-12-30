use crate::command_set::CommandSet;
use crate::handler::Handler;
use crate::node_argument::NodeArgument;
use bevy_ecs::resource::Resource;
use mcrs_command_graph::Graph;
use mcrs_minecraft_command::PermissionCheck;
use std::sync::Arc;

#[derive(Resource)]
pub struct CommandTree<S: CommandSet> {
    graph: Arc<SetGraph<S>>,
}

impl<S: CommandSet> Clone for CommandTree<S> {
    fn clone(&self) -> Self {
        Self {
            graph: Arc::clone(&self.graph),
        }
    }
}

pub type SetGraph<S> = Graph<NodeArgument<S>, PermissionCheck, Handler>;

impl<S: CommandSet> CommandTree<S> {
    pub fn new(graph: SetGraph<S>) -> Self {
        Self {
            graph: Arc::new(graph),
        }
    }

    pub fn graph(&self) -> &SetGraph<S> {
        &self.graph
    }
}
