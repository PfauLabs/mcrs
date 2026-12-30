use bevy_app::{App, FixedPostUpdate, Plugin};
use bevy_ecs::message::{Messages, signal_message_update_system};
use bevy_ecs::query::With;
use bevy_ecs::schedule::common_conditions::{any_match_filter, not};
use bevy_ecs::schedule::{IntoScheduleConfigs, Schedule, SingleThreadedExecutor, SystemCondition};
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, ServerSideConnection, TickWake};
use mcrs_minecraft_engine_packet_events::UnobservedPackets;
use mcrs_minecraft_engine_tick::messages_pending;

use crate::bridge_queue::OutboundQueue;
use crate::dim_inputs::DimInputsPlugin;
use crate::disconnect::DisconnectProtocolPlugin;
use crate::held_scenery::SceneryRelease;
use crate::inbound::bridge_inbound;
use crate::latency::measure_latency;
use crate::{bridge, dispatch};
use mcrs_minecraft_protocol::{configuration, game};

fn output_held(
    frames: Res<bridge::BridgeFrames>,
    pending: Res<bridge::PendingConnections>,
) -> bool {
    !frames.shared.is_empty() || !pending.batches.is_empty()
}

type Connected = (With<OutboundQueue>, With<ServerSideConnection>);

pub struct BridgePlugin;

impl Plugin for BridgePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BridgeTelemetry>();
        app.init_resource::<UnobservedPackets>();
        app.init_resource::<TickWake>();
        app.init_resource::<Messages<OutboundPlayerPacket>>();
        app.init_resource::<Messages<SceneryRelease>>();
        if let Err(error) =
            app.try_register_required_components::<ServerSideConnection, OutboundQueue>()
        {
            tracing::error!("a connection does not require its outbound queue: {error}");
        }
        app.add_observer(measure_latency::<configuration::ServerboundKeepAlive>);
        app.add_observer(measure_latency::<game::ServerboundKeepAlive>);

        app.init_resource::<bridge::PendingConnections>();
        app.init_resource::<bridge::BridgeFrames>();
        let mut flush = Schedule::new(bridge::OutboundFlush);
        flush.set_executor(SingleThreadedExecutor::new());
        app.add_schedule(flush);
        app.add_systems(
            bridge::OutboundFlush,
            (
                bridge::bridge_outbound.run_if(messages_pending::<OutboundPlayerPacket>),
                bridge::release_scenery.run_if(messages_pending::<SceneryRelease>),
                dispatch::dispatch_encode.run_if(any_match_filter::<Connected>),
                dispatch::release_frames
                    .run_if(not(any_match_filter::<Connected>).and_then(output_held)),
            )
                .chain(),
        );
        app.add_systems(
            FixedPostUpdate,
            (
                bridge::run_outbound_flush.after(signal_message_update_system),
                bridge_inbound,
            )
                .chain(),
        );

        app.add_plugins(DisconnectProtocolPlugin);
        app.add_plugins(DimInputsPlugin);
    }
}
