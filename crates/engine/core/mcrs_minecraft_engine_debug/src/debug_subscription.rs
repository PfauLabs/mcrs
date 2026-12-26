use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_debug_value::DebugTypes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player::Replicated;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundDebugSubscriptionRequest;
use mcrs_minecraft_replication::DebugReceiver;
use mcrs_minecraft_replication::OperatorStatus;
use mcrs_minecraft_replication::PlayerData;
use serde::Deserialize;
use serde::Serialize;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DebugSubscription(pub(crate) DebugTypes);

pub(crate) fn subscribe(
    event: On<Received<ServerboundDebugSubscriptionRequest>>,
    players: Query<(&Replicated, &PlayerOpLevel)>,
    mut events: ResMut<TileEvents>,
    mut commands: Commands,
) {
    let Some(request) = event.packet() else {
        return;
    };
    let subscription = DebugSubscription(request.types.0.iter().copied().collect());
    if let Ok((replicated, &level)) = players.get(event.entity) {
        push_receiver(&mut events, replicated, subscription, level);
    }
    commands.entity(event.entity).try_insert(subscription);
}

pub(crate) fn push_receiver(
    events: &mut TileEvents,
    replicated: &Replicated,
    DebugSubscription(types): DebugSubscription,
    level: PlayerOpLevel,
) {
    let receiver = DebugReceiver {
        types,
        operator: operator_status(level),
    };
    events.push(
        replicated.tile,
        replicated.id,
        EntityEvent::Data(PlayerData::DebugReceiver(receiver).into()),
    );
}

pub(crate) fn operator_status(level: PlayerOpLevel) -> OperatorStatus {
    if level.clamped() > 0 {
        OperatorStatus::Operator
    } else {
        OperatorStatus::NotOperator
    }
}
