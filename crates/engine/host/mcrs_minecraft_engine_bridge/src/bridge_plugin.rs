use bevy_app::{App, FixedPostUpdate, Plugin, Update};
use bevy_ecs::message::signal_message_update_system;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::schedule::common_conditions::{any_component_removed, any_match_filter, not};
use bevy_ecs::schedule::{IntoScheduleConfigs, Schedule, SingleThreadedExecutor, SystemCondition};
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_connection::BridgeTelemetry;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_session::SessionPlacement;
use mcrs_minecraft_engine_tick::messages_pending;

use crate::bridge;
use crate::bridge_queue::OutboundQueue;
use crate::dim_inputs::DimInputsPlugin;
use crate::disconnect::DisconnectProtocolPlugin;
use crate::latency::measure_latency;
use crate::online_count;
use mcrs_minecraft_protocol::{configuration, game};

fn frames_held(frames: Res<bridge::BridgeFrames>) -> bool {
    !frames.is_empty()
}

type Connected = (With<OutboundQueue>, With<ServerSideConnection>);

pub struct BridgePlugin;

impl Plugin for BridgePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BridgeTelemetry>();
        app.add_message::<OutboundPlayerPacket>();
        app.add_observer(bridge::attach_outbound_queue);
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
                bridge::dispatch_encode.run_if(any_match_filter::<Connected>),
                bridge::release_frames
                    .run_if(not(any_match_filter::<Connected>).and_then(frames_held)),
            )
                .chain(),
        );
        app.add_systems(
            FixedPostUpdate,
            (
                bridge::run_outbound_flush.after(signal_message_update_system),
                bridge::bridge_inbound,
            )
                .chain(),
        );

        app.add_systems(
            Update,
            online_count::send_online_count
                .run_if(
                    any_match_filter::<Changed<SessionPlacement>>
                        .or_eager(any_component_removed::<SessionPlacement>),
                )
                .in_set(HostNoticeSystems::OnlineCount),
        );

        app.add_plugins(DisconnectProtocolPlugin);
        app.add_plugins(DimInputsPlugin);
    }
}
