use crate::connection::ClientConnection;
use crate::connection_end::{ConnectionEnd, close_connection_later, configuration_end};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::prelude::{Commands, On, Query, Res};
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{EntityWorldMut, World};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::join::{Configuration, ConfigurationStep, Cookies, VanillaPack};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::configuration::{
    ServerboundAcceptCodeOfConduct, ServerboundFinishConfiguration,
};
use mcrs_minecraft_protocol::game::ClientboundStartConfiguration;
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::table::Row;
use mcrs_minecraft_protocol::{Packet, WritePacket};

#[derive(Resource)]
pub(crate) struct HoldsVanillaPack;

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
            client.raw.write_packet(&ServerboundFinishConfiguration);
        }
        if let Some(mut state) = entity.get_mut::<ConnectionState>() {
            state.set_if_neq(ConnectionState::Game);
        }
    });
}

pub fn accept_code_of_conduct(mut commands: Commands, connection: Entity) {
    commands
        .entity(connection)
        .queue_silenced(|mut entity: EntityWorldMut| {
            if let Some(mut client) = entity.get_mut::<ClientConnection>() {
                client.raw.write_packet(&ServerboundAcceptCodeOfConduct);
            }
        });
}

pub(crate) fn on_configuration_packet<R: Row>(
    event: On<Received<R>>,
    mut connections: Query<(&mut ClientConnection, &mut Configuration, &mut Cookies)>,
    holds_vanilla: Option<Res<HoldsVanillaPack>>,
    mut commands: Commands,
) {
    let Ok((mut connection, mut collected, mut cookies)) = connections.get_mut(event.entity) else {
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
        &mut cookies,
        &mut *connection.raw,
    ) {
        Ok(ConfigurationStep::Pending) => {}
        Ok(ConfigurationStep::Finished(configuration)) => commands.trigger(RegistriesReceived {
            entity: event.entity,
            configuration,
        }),
        Ok(ConfigurationStep::Refused(reason)) => close_connection_later(
            commands.reborrow(),
            event.entity,
            ConnectionEnd::Kicked(reason),
        ),
        Err(error) => {
            close_connection_later(commands.reborrow(), event.entity, configuration_end(error));
        }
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
    connection
        .raw
        .write_packet(&ServerboundConfigurationAcknowledged);
    state.set_if_neq(ConnectionState::Configuration);
    collected.set_if_neq(Configuration::default());
}
