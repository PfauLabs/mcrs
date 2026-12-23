use std::time::Duration;

use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::table::Row;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Latency(pub i32);

impl Latency {
    fn after(previous: Option<Self>, round_trip: Duration) -> Self {
        let millis = i32::try_from(round_trip.as_millis()).unwrap_or(i32::MAX);
        Self(previous.map_or(millis, |Self(previous)| {
            previous.saturating_mul(3).saturating_add(millis) / 4
        }))
    }
}

pub(crate) fn measure_latency<R: Row>(
    answer: On<Received<R>>,
    connections: Query<(&ServerSideConnection, Option<&Latency>)>,
    mut commands: Commands,
) {
    let Ok((connection, previous)) = connections.get(answer.entity) else {
        return;
    };
    let Some(round_trip) = connection.raw.round_trip() else {
        return;
    };
    let latency = Latency::after(previous.copied(), round_trip);
    if previous != Some(&latency) {
        commands.entity(answer.entity).insert(latency);
    }
}
