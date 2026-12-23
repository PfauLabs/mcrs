use crate::admission_request::request_admission;
use crate::join_sources::{PreparedJoin, enter_world, place_joins, request_joins};
use crate::session_state::{ConfigurationStep, SessionsById, duplicate_login_reason};
use bevy_app::{App, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{
    Changed, Commands, Entity, Mut, On, Query, Resource, Without, on_message, resource_exists,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleConfigs};
use bevy_ecs::system::ScheduleSystem;
use bevy_ecs::system::{Local, Res};
use bevy_state::prelude::in_state;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_bridge::{HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_channel::JoinPrepared;
use mcrs_minecraft_engine_connection::{ConnectionBuffers, ServerSideConnection};
use mcrs_minecraft_engine_dimension::DimensionList;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_registries::{EnabledFeatures, KnownPacks, SyncedRegistries};
use mcrs_minecraft_engine_session::{SessionAnchors, SessionPlacement};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::identity;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::common::Brand;
use mcrs_minecraft_protocol::common::ClientboundPayload;
use mcrs_minecraft_protocol::configuration::KnownPack;
use mcrs_minecraft_protocol::configuration::{
    ClientboundCustomPayload, ClientboundFinishConfiguration, ClientboundRegistryData,
};
use mcrs_minecraft_protocol::configuration::{
    ClientboundSelectKnownPacks, ClientboundUpdateEnabledFeatures, ClientboundUpdateTags,
};
use mcrs_minecraft_protocol::configuration::{
    ServerboundFinishConfiguration, ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::{EncodedBody, WritePacket};
use mcrs_minecraft_text::Text;
use tracing::{debug, info};

pub struct ConfigurationStatePlugin;

impl Plugin for ConfigurationStatePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            bevy_app::FixedPreUpdate,
            start_configuration()
                .after(mcrs_minecraft_engine_connection::NetworkSet::SpawnConnections),
        );
        app.add_observer(on_known_packs_response);
        app.add_observer(on_configuration_ack);
        app.add_observer(begin_entry);
        app.add_observer(enter_world);
        app.add_observer(on_game_configuration_ack);
        app.add_message::<JoinPrepared>();
        app.add_systems(
            Update,
            prepare_joins()
                .before(mcrs_minecraft_engine_bridge::bridge_inbound_to_channel)
                .before(crate::shutdown::shutdown_system),
        );
    }
}

pub fn start_configuration() -> ScheduleConfigs<ScheduleSystem> {
    on_configuration_enter.run_if(in_state(AppState::Playing))
}

#[derive(Resource)]
pub struct KnownPackOffer(pub bool);

pub fn known_pack_offer(
    offer: bool,
    known: &KnownPacks,
) -> Vec<mcrs_minecraft_datapack::KnownPack> {
    if offer { known.0.clone() } else { Vec::new() }
}

pub fn offered_pack(pack: &mcrs_minecraft_datapack::KnownPack) -> KnownPack<'_> {
    KnownPack {
        namespace: &pack.namespace,
        id: &pack.id,
        version: &pack.version,
    }
}

pub fn negotiated(offered: &[mcrs_minecraft_datapack::KnownPack], reply: &[KnownPack]) -> bool {
    !offered.is_empty()
        && offered.len() == reply.len()
        && offered
            .iter()
            .zip(reply)
            .all(|(offered, replied)| offered_pack(offered) == *replied)
}

fn on_configuration_enter(
    mut query: Query<
        (Entity, &mut ServerSideConnection, &ConnectionState),
        (Changed<ConnectionState>, Without<ConfigurationStep>),
    >,
    offer: Option<Res<KnownPackOffer>>,
    known: Res<KnownPacks>,
    features: Res<EnabledFeatures>,
    mut buffers: Local<ConnectionBuffers>,
    mut commands: Commands,
) {
    for (entity, mut con, conn_state) in query.iter_mut() {
        if *conn_state != ConnectionState::Configuration {
            continue;
        }

        let mut writer = con.raw.writer(&mut buffers);
        writer.write_packet(&ClientboundCustomPayload(ClientboundPayload::Brand(
            Brand {
                brand: identity::BRAND,
            },
        )));
        writer.write_packet(&ClientboundUpdateEnabledFeatures {
            features: features
                .0
                .iter()
                .map(|feature| feature.as_location())
                .collect(),
        });
        let offer = offer.as_deref().is_none_or(|offer| offer.0);
        let offered = known_pack_offer(offer, &known);
        writer.write_packet(&ClientboundSelectKnownPacks {
            known_packs: offered.iter().map(offered_pack).collect(),
        });
        commands
            .entity(entity)
            .insert(ConfigurationStep::KnownPacks(offered));
    }
}

pub fn on_known_packs_response(
    event: On<Received<ServerboundSelectKnownPacks<'static>>>,
    mut connections: Query<(
        &mut ServerSideConnection,
        Option<&mut ConfigurationStep>,
        Option<&HostAnchorRef>,
    )>,
    placements: Query<&SessionPlacement>,
    synced: Res<SyncedRegistries>,
    mut buffers: Local<ConnectionBuffers>,
    mut commands: Commands,
) {
    let Ok((mut con, step, anchor)) = connections.get_mut(event.entity) else {
        return;
    };
    let Some(packs_response) = event.packet() else {
        return;
    };
    let Some(mut step) = step else {
        refuse_out_of_step(commands, event.entity, &mut con);
        return;
    };
    let ConfigurationStep::KnownPacks(offered) = &*step else {
        refuse_out_of_step(commands.reborrow(), event.entity, &mut con);
        return;
    };

    debug!(
        client_known_count = packs_response.known_packs.len(),
        "Received KnownPacks response"
    );

    let network = &synced.0;
    let known = negotiated(offered, &packs_response.known_packs);
    let mut writer = con.raw.writer(&mut buffers);
    for body in network.registry_data(known) {
        writer.write_packet(&EncodedBody::<ClientboundRegistryData>::new(body));
    }
    writer.write_packet(&EncodedBody::<ClientboundUpdateTags>::new(network.tags()));

    let in_world = anchor
        .and_then(|&HostAnchorRef(anchor)| placements.get(anchor).ok())
        .is_some_and(|placement| placement.place().in_world());
    if in_world {
        finish(&mut con, &mut buffers, step);
    } else {
        step.set_if_neq(ConfigurationStep::Preparing);
    }
}

fn finish(
    con: &mut ServerSideConnection,
    buffers: &mut ConnectionBuffers,
    mut step: Mut<ConfigurationStep>,
) {
    con.raw
        .writer(buffers)
        .write_packet(&ClientboundFinishConfiguration);
    con.raw.check_play_moves();
    step.set_if_neq(ConfigurationStep::Finishing);
}

fn finish_prepared_joins(
    mut prepared: MessageReader<JoinPrepared>,
    anchors: Res<SessionAnchors>,
    sessions: Query<(&SessionPlacement, &SessionConnection)>,
    mut connections: Query<(&mut ServerSideConnection, &mut ConfigurationStep)>,
    mut buffers: Local<ConnectionBuffers>,
    mut commands: Commands,
) {
    for message in prepared.read() {
        let Some(anchor) = anchors.get(message.session) else {
            continue;
        };
        let Ok((placement, connection)) = sessions.get(anchor) else {
            continue;
        };
        let join = PreparedJoin::from(message);
        if !join.is_for(placement.place()) {
            continue;
        }
        commands.entity(anchor).insert(join);
        let connection = connection.entity();
        if let Ok((mut con, step)) = connections.get_mut(connection)
            && *step == ConfigurationStep::Preparing
        {
            finish(&mut con, &mut buffers, step);
        }
        commands.trigger(EntryDue { connection });
    }
}

fn refuse_out_of_step(mut commands: Commands, connection: Entity, con: &mut ServerSideConnection) {
    con.kick(Text::translate("disconnect.packetError", Vec::new()));
    commands.entity(connection).remove::<ServerSideConnection>();
}

#[derive(EntityEvent, Clone, Copy, Debug)]
struct EntryDue {
    #[event_target]
    connection: Entity,
}

fn on_configuration_ack(
    event: On<Received<ServerboundFinishConfiguration>>,
    mut connections: Query<(&mut ServerSideConnection, Option<&mut ConfigurationStep>)>,
    mut commands: Commands,
) {
    let Ok((mut con, step)) = connections.get_mut(event.entity) else {
        return;
    };
    match step {
        Some(mut step) if *step == ConfigurationStep::Finishing => {
            step.set_if_neq(ConfigurationStep::Acknowledged);
            commands.trigger(EntryDue {
                connection: event.entity,
            });
        }
        _ => refuse_out_of_step(commands, event.entity, &mut con),
    }
}

fn begin_entry(
    due: On<EntryDue>,
    states: Query<&ConnectionState>,
    mut connections: Query<(
        &GameProfile,
        &HostAnchorRef,
        &mut ServerSideConnection,
        &ConfigurationStep,
    )>,
    joins: Query<(&SessionPlacement, Option<&PreparedJoin>)>,
    sessions: SessionsById,
    mut commands: Commands,
) {
    let Ok((profile, &HostAnchorRef(own), mut con, step)) = connections.get_mut(due.connection)
    else {
        return;
    };
    let ready = joins.get(own).is_ok_and(|(placement, prepared)| {
        let place = placement.place();
        place.in_world() || prepared.is_some_and(|prepared| prepared.is_for(place))
    });
    if *step != ConfigurationStep::Acknowledged || !ready {
        return;
    }
    let in_play = |connection| states.get(connection) == Ok(&ConnectionState::Game);
    if sessions.in_world(profile.id, Some(own), in_play) {
        con.kick(duplicate_login_reason());
        commands
            .entity(due.connection)
            .remove::<ServerSideConnection>();
        return;
    }
    request_admission(commands, due.connection, profile.clone());
}

fn on_game_configuration_ack(
    event: On<Received<ServerboundConfigurationAcknowledged>>,
    mut query: Query<(Entity, &mut ConnectionState)>,
) {
    let Ok((entity, mut state)) = query.get_mut(event.entity) else {
        return;
    };
    info!("Player {:?} acknowledged reconfiguration", entity);
    state.set_if_neq(ConnectionState::Configuration);
}

fn prepare_joins() -> ScheduleConfigs<ScheduleSystem> {
    (
        request_joins,
        place_joins.run_if(resource_exists::<DimensionList>),
        finish_prepared_joins.run_if(on_message::<JoinPrepared>),
    )
        .chain()
}
