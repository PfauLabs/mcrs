use std::time::Duration;

use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::table::Row;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub struct Latency(pub i32);

impl From<Duration> for Latency {
    fn from(latency: Duration) -> Self {
        Self(i32::try_from(latency.as_millis()).unwrap_or(i32::MAX))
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
    let Some(latency) = connection.raw.latency().map(Latency::from) else {
        return;
    };
    if previous != Some(&latency) {
        commands.entity(answer.entity).try_insert(latency);
    }
}
