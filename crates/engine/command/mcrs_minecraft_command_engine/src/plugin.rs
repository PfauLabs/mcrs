use crate::command_limits::CommandLimits;
use crate::command_queue::{
    CommandQueue, queue_command_line, queue_signed_command_line, queue_suggestion_request,
};
use crate::command_tree_packets::encode_trees;
use crate::pass::{PassBuffers, commands_pending, run_commands};
use crate::waiting::{Waiting, end_waits_of_player};
use bevy_app::{App, AppExit, FixedPreUpdate, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_command_context::{
    CommandSet, CommandTargets, CommandTree, NodeArgument, Parser, PluginArgument, SetGraph,
};
use mcrs_minecraft_command_effects::{
    CommandMessages, CommandOutbox, CommandTreeBuilder, FrozenCommands, HandlerDefinitions,
    Handlers,
};
use mcrs_minecraft_engine_channel::{CommandHandoff, CommandWaits};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_player::InboundDispatch;
use mcrs_minecraft_engine_player::drain_inbound_player_despawn;
use mcrs_minecraft_engine_player_state::PlayerMotionSet;
use mcrs_minecraft_engine_shared::{CommandTreePackets, DimInboxDrain};
use std::marker::PhantomData;

pub struct CommandPlugin<S>(PhantomData<fn() -> S>);

impl<S> CommandPlugin<S> {
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<S> Default for CommandPlugin<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: CommandSet> Plugin for CommandPlugin<S> {
    fn build(&self, app: &mut App) {
        app.init_resource::<CommandTreeBuilder<S>>();
        app.init_resource::<CommandLimits>();
    }

    fn finish(&self, app: &mut App) {
        let Some(tree) = app.world_mut().remove_resource::<CommandTreeBuilder<S>>() else {
            return;
        };
        let FrozenCommands { graph, definitions } = match tree.freeze() {
            Ok(commands) => commands,
            Err(errors) => {
                for error in errors {
                    tracing::error!("the command tree does not freeze: {error}");
                }
                app.world_mut().write_message(AppExit::error());
                return;
            }
        };
        for argument in plugin_arguments(&graph) {
            app.world_mut().remove_resource_by_id(argument.values);
        }
        let limits = app
            .world()
            .get_resource::<CommandLimits>()
            .copied()
            .unwrap_or_default();
        match encode_trees::<S>(&graph) {
            Ok(packets) => {
                let tree = CommandTree::<S>::new(graph);
                app.insert_resource(tree.clone());
                app.add_dimension_plugin(DimCommandPlugin::<S> {
                    packets,
                    tree,
                    definitions,
                    limits,
                });
            }
            Err(error) => {
                tracing::error!("the command tree does not encode: {error:#}");
                app.world_mut().write_message(AppExit::error());
            }
        }
    }
}

fn plugin_arguments<S: CommandSet>(
    graph: &SetGraph<S>,
) -> impl Iterator<Item = &PluginArgument<S>> {
    let arguments = graph.nodes().filter_map(|(_, node)| node.argument());
    arguments.filter_map(NodeArgument::plugin)
}

struct DimCommandPlugin<S: CommandSet> {
    packets: CommandTreePackets,
    tree: CommandTree<S>,
    definitions: HandlerDefinitions,
    limits: CommandLimits,
}

impl<S: CommandSet> Clone for DimCommandPlugin<S> {
    fn clone(&self) -> Self {
        Self {
            packets: self.packets.clone(),
            tree: self.tree.clone(),
            definitions: self.definitions.clone(),
            limits: self.limits,
        }
    }
}

impl<S: CommandSet> Plugin for DimCommandPlugin<S> {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        for argument in plugin_arguments(self.tree.graph()) {
            if !(argument.is_installed)(app.world(), argument.index) {
                tracing::error!("a dimension misses the value of an argument type of a plugin");
            }
        }
        app.insert_resource(self.packets.clone());
        app.insert_resource(self.tree.clone());
        app.insert_resource(self.limits);
        app.insert_resource(Handlers::new(self.definitions.clone()));
        app.init_resource::<CommandTargets>();
        app.init_resource::<CommandOutbox>();
        app.init_resource::<CommandMessages>();
        app.init_resource::<CommandQueue>();
        app.init_resource::<PassBuffers>();
        app.init_resource::<Waiting>();
        app.init_resource::<CommandWaits>();
        app.init_resource::<Parser<S>>();
        app.add_message::<CommandHandoff>();
        app.add_observer(queue_command_line)
            .add_observer(queue_signed_command_line)
            .add_observer(queue_suggestion_request)
            .add_observer(end_waits_of_player);
        app.add_systems(
            FixedPreUpdate,
            run_commands::<S>
                .run_if(commands_pending)
                .after(DimInboxDrain::After)
                .after(InboundDispatch)
                .after(PlayerMotionSet::OrderRequests)
                .after(drain_inbound_player_despawn),
        );
    }
}
