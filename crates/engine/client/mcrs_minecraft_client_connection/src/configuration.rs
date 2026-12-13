use crate::connection::ClientConnection;
use crate::connection_end::{ConnectionEnd, close_connection_later};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::prelude::{Commands, On, Query, Res};
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::join::{Configuration, VanillaPack};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::game::ClientboundStartConfiguration;
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::table::Row;
use mcrs_minecraft_protocol::{Packet, WritePacket};

#[derive(Resource)]
pub struct HoldsVanillaPack;

#[derive(EntityEvent, Debug)]
pub struct RegistriesReceived {
    pub entity: Entity,
    pub configuration: Configuration,
}

pub fn finish_configuration(mut commands: Commands, connection: Entity) {
    commands.queue(move |world: &mut World| {
        let Ok(mut entity) = world.get_entity_mut(connection) else {
            return;
        };
        if let Some(mut client) = entity.get_mut::<ClientConnection>() {
            client.write_packet(&ServerboundFinishConfiguration);
        }
        if let Some(mut state) = entity.get_mut::<ConnectionState>() {
            state.set_if_neq(ConnectionState::Game);
        }
    });
}

pub(crate) fn on_configuration_packet<R: Row>(
    event: On<Received<R>>,
    mut connections: Query<(&mut ClientConnection, &mut Configuration)>,
    holds_vanilla: Option<Res<HoldsVanillaPack>>,
    mut commands: Commands,
) {
    let Ok((mut connection, mut collected)) = connections.get_mut(event.entity) else {
        return;
    };
    match collected.read(
        <R::Packet<'static> as Packet>::ID,
        event.data(),
        if holds_vanilla.is_some() {
            VanillaPack::Held
        } else {
            VanillaPack::Absent
        },
        &mut *connection,
    ) {
        Ok(None) => {}
        Ok(Some(configuration)) => commands.trigger(RegistriesReceived {
            entity: event.entity,
            configuration,
        }),
        Err(error) => close_connection_later(
            commands.reborrow(),
            event.entity,
            ConnectionEnd::PacketError {
                packet: <R::Packet<'static> as Packet>::NAME,
                cause: format!("{error:#}"),
            },
        ),
    }
}

pub(crate) fn on_start_configuration(
    event: On<Received<ClientboundStartConfiguration>>,
    mut connections: Query<(
        &mut ClientConnection,
        &mut ConnectionState,
        &mut Configuration,
    )>,
) {
    let Ok((mut connection, mut state, mut collected)) = connections.get_mut(event.entity) else {
        return;
    };
    connection.write_packet(&ServerboundConfigurationAcknowledged);
    state.set_if_neq(ConnectionState::Configuration);
    collected.set_if_neq(Configuration::default());
}
