use crate::command_limits::CommandLimits;
use crate::command_queue::{
    CommandQueue, queue_command_line, queue_signed_command_line, queue_suggestion_request,
    reject_illegal_command_line, reject_invalid_signed_command,
};
use crate::command_tree_packets::CommandTreePackets;
use crate::pass::{PassBuffers, commands_pending, run_commands};
use bevy_app::{App, FixedPreUpdate, Plugin, Update};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::Res;
use mcrs_minecraft_command_context::{
    CommandSet, CommandTargets, CommandTree, RunningCommand, SetGraph,
};
use mcrs_minecraft_command_effects::{
    CommandHandlers, CommandOutbox, CommandTreeBuilder, ModifierHandlers,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, WallClock};
use mcrs_minecraft_engine_channel::CommandHandoff;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_player::InboundDispatch;
use mcrs_minecraft_engine_player::drain_inbound_player_despawn;
use mcrs_minecraft_engine_shared::{AnswerOpLevel, DimInboxDrain, OpLevelAnnounced};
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
        app.insert_resource(CommandTreeBuilder::<S>::default());
        app.init_resource::<CommandLimits>();
        app.add_observer(reject_illegal_command_line)
            .add_observer(reject_invalid_signed_command);
    }

    fn finish(&self, app: &mut App) {
        let Some(tree) = app.world_mut().remove_resource::<CommandTreeBuilder<S>>() else {
            return;
        };
        let graph = match tree.freeze() {
            Ok(graph) => graph,
            Err(error) => {
                tracing::error!("the command tree does not freeze: {error}");
                return;
            }
        };
        let limits = app
            .world()
            .get_resource::<CommandLimits>()
            .copied()
            .unwrap_or_default();
        match CommandTreePackets::new::<S>(&graph) {
            Ok(packets) => {
                app.insert_resource(CommandTree::<S>::new(graph.clone()));
                app.add_dimension_plugin(DimCommandPlugin::<S> {
                    packets,
                    graph,
                    limits,
                });
            }
            Err(error) => tracing::error!("the command tree does not encode: {error:#}"),
        }
    }
}

struct DimCommandPlugin<S: CommandSet> {
    packets: CommandTreePackets,
    graph: SetGraph<S>,
    limits: CommandLimits,
}

impl<S: CommandSet> Clone for DimCommandPlugin<S> {
    fn clone(&self) -> Self {
        Self {
            packets: self.packets.clone(),
            graph: self.graph.clone(),
            limits: self.limits,
        }
    }
}

impl<S: CommandSet> Plugin for DimCommandPlugin<S> {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.packets.clone());
        app.insert_resource(CommandTree::<S>::new(self.graph.clone()));
        app.insert_resource(self.limits);
        app.init_resource::<CommandHandlers>();
        app.init_resource::<ModifierHandlers>();
        app.init_resource::<RunningCommand>();
        app.init_resource::<CommandTargets>();
        app.init_resource::<CommandOutbox>();
        app.init_resource::<CommandQueue>();
        app.init_resource::<PassBuffers>();
        app.init_resource::<WallClock>();
        app.add_message::<OpLevelAnnounced>();
        app.add_message::<CommandHandoff>();
        app.add_observer(queue_command_line)
            .add_observer(queue_signed_command_line)
            .add_observer(queue_suggestion_request);
        app.add_systems(
            Update,
            send_command_tree
                .run_if(on_message::<OpLevelAnnounced>)
                .in_set(AnswerOpLevel),
        );
        app.add_systems(
            FixedPreUpdate,
            run_commands::<S>
                .run_if(commands_pending)
                .after(DimInboxDrain::After)
                .after(InboundDispatch)
                .after(drain_inbound_player_despawn),
        );
    }
}

fn send_command_tree(
    mut announced: MessageReader<OpLevelAnnounced>,
    packets: Res<CommandTreePackets>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
) {
    for announced in announced.read() {
        if let Some(packet) = packets.to_player(announced.session, announced.level) {
            packet_writer.write(packet);
        }
    }
}
