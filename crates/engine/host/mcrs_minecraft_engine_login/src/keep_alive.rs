use crate::session_state::ConfigurationStep;
use bevy_app::{App, FixedPreUpdate, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Query, Res};
use bevy_ecs::query::Changed;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Populated;
use mcrs_minecraft_engine_bridge::Latency;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_world::TickInstant;
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol::configuration::ClientboundKeepAlive as ConfigurationRequest;
use mcrs_minecraft_protocol::configuration::ServerboundKeepAlive as ConfigurationResponse;
use mcrs_minecraft_protocol::game::ClientboundKeepAlive as GameRequest;
use mcrs_minecraft_protocol::game::ServerboundKeepAlive as GameResponse;
use std::time::Duration;
use tracing::{debug, warn};

const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);

pub struct KeepAlivePlugin;

impl Plugin for KeepAlivePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedPreUpdate,
            (send_keepalive, new_connection)
                .after(mcrs_minecraft_engine_connection::NetworkSet::SpawnConnections),
        );
        app.add_systems(
            Update,
            drop_unanswered.after(mcrs_minecraft_engine_connection::run_event_loop),
        );
        app.add_observer(on_configuration_response);
        app.add_observer(on_game_response);
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepAlive {
    Idle { since: Instant },
    Awaiting { challenge: i64, sent: Instant },
}

pub fn new_connection(
    query: Populated<(Entity, &ConnectionState), Changed<ConnectionState>>,
    tick: Res<TickInstant>,
    mut commands: Commands,
) {
    for (entity, state) in query.iter() {
        if *state == ConnectionState::Login {
            commands.entity(entity).remove::<KeepAlive>();
            continue;
        }
        commands
            .entity(entity)
            .insert(KeepAlive::Idle { since: tick.0 });
    }
}

pub fn send_keepalive(
    mut query: Populated<(
        &mut ServerSideConnection,
        &ConnectionState,
        &mut KeepAlive,
        Option<&ConfigurationStep>,
    )>,
    tick: Res<TickInstant>,
) {
    let TickInstant(now) = *tick;
    for (mut con, conn_state, mut state, step) in query.iter_mut() {
        let KeepAlive::Idle { since } = *state else {
            continue;
        };
        if awaits_acknowledgement(step) || now.saturating_duration_since(since) < KEEPALIVE_INTERVAL
        {
            continue;
        }
        let challenge = rand::random();
        debug!(
            "Sending keepalive to {} with payload {}",
            con.remote_addr(),
            challenge
        );
        let request = mcrs_minecraft_protocol::common::KeepAlive { payload: challenge };
        match conn_state {
            ConnectionState::Configuration => {
                con.write_packet(&ConfigurationRequest(request));
            }
            ConnectionState::Game => con.write_packet(&GameRequest(request)),
            ConnectionState::Handshaking | ConnectionState::Status | ConnectionState::Login => {
                continue;
            }
        }
        state.set_if_neq(KeepAlive::Awaiting {
            challenge,
            sent: now,
        });
    }
}

pub fn drop_unanswered(
    query: Populated<(
        Entity,
        &ServerSideConnection,
        &KeepAlive,
        Option<&ConfigurationStep>,
    )>,
    tick: Res<TickInstant>,
    mut commands: Commands,
) {
    let TickInstant(now) = *tick;
    for (entity, con, state, step) in query.iter() {
        match *state {
            KeepAlive::Awaiting { sent, .. }
                if now.saturating_duration_since(sent) >= KEEPALIVE_INTERVAL =>
            {
                warn!("Keepalive timeout for {}", con.remote_addr());
            }
            KeepAlive::Idle { since }
                if awaits_acknowledgement(step)
                    && now.saturating_duration_since(since) >= 2 * KEEPALIVE_INTERVAL =>
            {
                warn!(
                    "{} did not enter the world after the finish of the configuration",
                    con.remote_addr()
                );
            }
            _ => continue,
        }
        commands.entity(entity).remove::<ServerSideConnection>();
    }
}

fn awaits_acknowledgement(step: Option<&ConfigurationStep>) -> bool {
    matches!(
        step,
        Some(ConfigurationStep::Finishing | ConfigurationStep::Acknowledged)
    )
}

fn on_configuration_response(
    event: On<Received<ConfigurationResponse>>,
    query: Query<(&ServerSideConnection, &mut KeepAlive, Option<&Latency>)>,
    commands: Commands,
) {
    if let Some(packet) = event.packet() {
        let arrived = event.arrival().unwrap_or_else(Instant::now);
        handle_keepalive_response(event.entity, packet.0, query, arrived, commands);
    }
}

fn on_game_response(
    event: On<Received<GameResponse>>,
    query: Query<(&ServerSideConnection, &mut KeepAlive, Option<&Latency>)>,
    commands: Commands,
) {
    if let Some(packet) = event.packet() {
        let arrived = event.arrival().unwrap_or_else(Instant::now);
        handle_keepalive_response(event.entity, packet.0, query, arrived, commands);
    }
}

fn handle_keepalive_response(
    entity: Entity,
    keep_alive: mcrs_minecraft_protocol::common::KeepAlive,
    mut query: Query<(&ServerSideConnection, &mut KeepAlive, Option<&Latency>)>,
    arrived: Instant,
    mut commands: Commands,
) {
    let Ok((con, mut state, latency)) = query.get_mut(entity) else {
        return;
    };
    debug!("Keepalive response: {:?}", keep_alive);
    match *state {
        KeepAlive::Awaiting { challenge, sent } if keep_alive.payload == challenge => {
            state.set_if_neq(KeepAlive::Idle { since: sent });
            let round_trip = i32::try_from(arrived.saturating_duration_since(sent).as_millis())
                .unwrap_or(i32::MAX);
            let sampled = latency.map_or(Latency(round_trip), |latency| latency.sample(round_trip));
            if latency != Some(&sampled) {
                commands.entity(entity).insert(sampled);
            }
        }
        _ => {
            warn!(
                "Keepalive failed for {}: got {} while {:?}",
                con.remote_addr(),
                keep_alive.payload,
                *state
            );
            commands.entity(entity).remove::<ServerSideConnection>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use bytes::Bytes;
    use mcrs_minecraft_network::RawConnection;

    const CHALLENGE: i64 = 7;

    fn respond(world: &mut World, connection: Entity, arrival: Instant) {
        world.trigger(Received::<GameResponse>::arrived(
            connection,
            Bytes::copy_from_slice(&CHALLENGE.to_be_bytes()),
            arrival,
        ));
        world.flush();
    }

    #[test]
    fn latency_counts_to_the_arrival_and_is_not_rewritten_when_it_stays() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let sent = Instant::now();
        let arrival = sent + Duration::from_millis(20);
        let mut world = World::new();
        world.add_observer(on_game_response);
        let (raw, _outgoing, _inbound) = RawConnection::new_for_test_full(1);
        let awaiting = KeepAlive::Awaiting {
            challenge: CHALLENGE,
            sent,
        };
        let connection = world
            .spawn((ServerSideConnection { raw: Box::new(raw) }, awaiting))
            .id();

        respond(&mut world, connection, arrival);
        assert_eq!(world.get::<Latency>(connection), Some(&Latency(20)));

        let changed = |world: &World| {
            world
                .entity(connection)
                .get_change_ticks::<Latency>()
                .map(|ticks| ticks.changed)
        };
        let measured = changed(&world);
        world.increment_change_tick();
        world.entity_mut(connection).insert(awaiting);
        respond(&mut world, connection, arrival);
        assert_eq!(
            changed(&world),
            measured,
            "a repeated round trip keeps the latency, so viewers get no update"
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Outcome {
        Challenged,
        Waits,
        Dropped,
    }

    #[test]
    fn no_configuration_challenge_follows_the_finish_of_the_configuration() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let rows = [
            (false, KEEPALIVE_INTERVAL, Outcome::Challenged),
            (true, KEEPALIVE_INTERVAL, Outcome::Waits),
            (true, 2 * KEEPALIVE_INTERVAL, Outcome::Dropped),
        ];
        for (awaiting_ack, idle, expected) in rows {
            let since = Instant::now();
            let mut world = World::new();
            world.insert_resource(TickInstant(since + idle));
            let (raw, _outgoing, _inbound) = RawConnection::new_for_test_full(1);
            let connection = world
                .spawn((
                    ServerSideConnection { raw: Box::new(raw) },
                    ConnectionState::Configuration,
                    KeepAlive::Idle { since },
                ))
                .id();
            if awaiting_ack {
                world
                    .entity_mut(connection)
                    .insert(ConfigurationStep::Finishing);
            }
            world.run_system_once(send_keepalive).unwrap();
            world.run_system_once(drop_unanswered).unwrap();
            let outcome = match world.get::<KeepAlive>(connection) {
                _ if world.get::<ServerSideConnection>(connection).is_none() => Outcome::Dropped,
                Some(KeepAlive::Awaiting { .. }) => Outcome::Challenged,
                _ => Outcome::Waits,
            };
            assert_eq!(
                outcome, expected,
                "a client that was sent the finish of the configuration reads play packets, so no \
                 challenge goes to it, but it must acknowledge in time: awaiting the \
                 acknowledgement {awaiting_ack}, idle for {idle:?}"
            );
        }
    }
}
