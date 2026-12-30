use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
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
#[component(storage = "SparseSet")]
pub(crate) struct DebugSubscription {
    pub(crate) current: DebugTypes,
    #[serde(skip)]
    pub(crate) lost: DebugTypes,
}

pub(crate) fn subscribe(
    event: On<Received<ServerboundDebugSubscriptionRequest>>,
    mut players: Query<&mut DebugSubscription>,
    mut commands: Commands,
) {
    let Some(request) = event.packet() else {
        return;
    };
    let current: DebugTypes = request.types.0.iter().copied().collect();
    if let Ok(mut subscription) = players.get_mut(event.entity) {
        let lost = subscription
            .lost
            .union(subscription.current.difference(current));
        subscription.set_if_neq(DebugSubscription { current, lost });
    } else {
        commands.entity(event.entity).try_insert(DebugSubscription {
            current,
            lost: DebugTypes::NONE,
        });
    }
}

pub(crate) fn push_receiver(
    events: &mut TileEvents,
    replicated: &Replicated,
    types: DebugTypes,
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
