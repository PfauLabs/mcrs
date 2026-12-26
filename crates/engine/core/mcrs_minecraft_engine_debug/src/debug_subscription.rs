use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use mcrs_minecraft_debug_value::DebugTypes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundDebugSubscriptionRequest;
use serde::Deserialize;
use serde::Serialize;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DebugSubscription(pub(crate) DebugTypes);

pub(crate) fn subscribe(
    event: On<Received<ServerboundDebugSubscriptionRequest>>,
    mut commands: Commands,
) {
    let Some(request) = event.packet() else {
        return;
    };
    let types = request.types.0.iter().copied().collect();
    commands
        .entity(event.entity)
        .try_insert(DebugSubscription(types));
}
