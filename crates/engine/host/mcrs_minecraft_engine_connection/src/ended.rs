use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_network::EndReason;

use crate::telemetry::BridgeTelemetry;

#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub(crate) struct Ended(pub(crate) DisconnectCause);

pub(crate) fn count_end(mut world: DeferredWorld, context: HookContext) {
    let cause = world
        .get::<Ended>(context.entity)
        .map_or(DisconnectCause::Unspecified, |ended| ended.0);
    if let Some(mut telemetry) = world.get_resource_mut::<BridgeTelemetry>() {
        telemetry.disconnects.count(cause);
    }
}

pub(crate) fn cause_of(end: EndReason) -> DisconnectCause {
    match end {
        EndReason::PeerClosed => DisconnectCause::PeerClosed,
        EndReason::Io(_) => DisconnectCause::SocketFailed,
        EndReason::Frame(_) => DisconnectCause::MalformedFrame,
        EndReason::Budget(_) => DisconnectCause::OverBudget,
        EndReason::Transform(_) => DisconnectCause::NotTranslated,
        EndReason::Timeout => DisconnectCause::TimedOut,
        EndReason::UnexpectedKeepAlive => DisconnectCause::UnexpectedKeepAlive,
        EndReason::Stalled => DisconnectCause::Stalled,
        _ => DisconnectCause::Internal,
    }
}
