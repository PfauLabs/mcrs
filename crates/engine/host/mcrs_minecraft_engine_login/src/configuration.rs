use crate::admission::{LoginRefusal, LoginRefusals};
use crate::admission_request::request_entry;
use crate::join_sources::{PreparedJoin, place_joins, request_joins};
use crate::login::NetworkCompressionThreshold;
use crate::registry_records::RegistryRecords;
use crate::session_state::{ConfigurationStep, SessionsById, duplicate_login_reason};
use bevy_app::{App, AppExit, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{
    Changed, Commands, Entity, Mut, On, Query, ResMut, Resource, Without, on_message,
    resource_exists,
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
use mcrs_minecraft_engine_registries::{EnabledFeatures, KnownPacks};
use mcrs_minecraft_engine_session::{SessionAnchors, SessionPlacement};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::identity;
use mcrs_minecraft_protocol::common::Brand;
use mcrs_minecraft_protocol::common::ClientboundPayload;
use mcrs_minecraft_protocol::configuration::KnownPack;
use mcrs_minecraft_protocol::configuration::{
    ClientboundCustomPayload, ClientboundFinishConfiguration,
};
use mcrs_minecraft_protocol::configuration::{
    ClientboundSelectKnownPacks, ClientboundUpdateEnabledFeatures,
};
use mcrs_minecraft_protocol::configuration::{
    ServerboundFinishConfiguration, ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::{CompressionThreshold, ConnectionState, WritePacket};
use mcrs_minecraft_registries::{ClientPacks, CurrentRegistries};
use mcrs_minecraft_text::Text;
use tracing::{debug, error};

pub struct ConfigurationStatePlugin;

impl Plugin for ConfigurationStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetworkCompressionThreshold>();
        app.init_resource::<LoginRefusals>();
        app.add_systems(
            bevy_app::FixedPreUpdate,
            start_configuration()
                .after(mcrs_minecraft_engine_connection::NetworkSet::SpawnConnections),
        );
        app.add_observer(on_known_packs_response);
        app.add_observer(on_configuration_ack);
        app.add_observer(begin_entry);
        app.add_observer(refuse_configuration_ack);
        app.add_message::<JoinPrepared>();
        app.add_systems(
            Update,
            prepare_joins().before(crate::shutdown::shutdown_system),
        );
    }

    fn finish(&self, app: &mut App) {
        let world = app.world_mut();
        let threshold = CompressionThreshold(world.resource::<NetworkCompressionThreshold>().0);
        let records = world
            .get_resource::<CurrentRegistries>()
            .ok_or_else(|| "no plugin that finished before this one loaded them".to_owned())
            .and_then(|registries| RegistryRecords::new(registries, threshold));
        match records {
            Ok(records) => {
                world.insert_resource(records);
            }
            Err(error) => {
                error!("the registries cannot be sent to a client: {error}");
                world.write_message(AppExit::error());
            }
        }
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

pub fn negotiated(
    offered: &[mcrs_minecraft_datapack::KnownPack],
    reply: &[KnownPack],
) -> ClientPacks {
    let repeated = offered.len() == reply.len()
        && offered
            .iter()
            .zip(reply)
            .all(|(offered, replied)| offered_pack(offered) == *replied);
    if repeated && !offered.is_empty() {
        ClientPacks::Known
    } else {
        ClientPacks::Unknown
    }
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
            .try_insert(ConfigurationStep::KnownPacks(offered));
    }
}

fn on_known_packs_response(
    event: On<Received<ServerboundSelectKnownPacks<'static>>>,
    mut connections: Query<(&mut ServerSideConnection, Option<&mut ConfigurationStep>)>,
    mut registries: ResMut<RegistryRecords>,
    mut refusals: ResMut<LoginRefusals>,
    mut commands: Commands,
) {
    let Ok((mut con, step)) = connections.get_mut(event.entity) else {
        return;
    };
    let Some(packs_response) = event.packet() else {
        return;
    };
    let Some(mut step) = step else {
        refuse_out_of_step(commands, event.entity, &mut con, &mut refusals);
        return;
    };
    let ConfigurationStep::KnownPacks(offered) = &*step else {
        refuse_out_of_step(commands.reborrow(), event.entity, &mut con, &mut refusals);
        return;
    };

    debug!(
        client_known_count = packs_response.known_packs.len(),
        "Received KnownPacks response"
    );

    let packs = negotiated(offered, &packs_response.known_packs);
    let sent = con
        .raw
        .append_prepared(|transform| registries.install(transform, packs));
    if let Err(error) = sent {
        debug!("the registries are not sent: {error}");
        return;
    }

    step.set_if_neq(ConfigurationStep::Preparing);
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
        commands.entity(anchor).try_insert(join);
        let connection = connection.entity();
        if let Ok((mut con, step)) = connections.get_mut(connection)
            && *step == ConfigurationStep::Preparing
        {
            finish(&mut con, &mut buffers, step);
        }
        commands.trigger(EntryDue { connection });
    }
}

fn refuse_out_of_step(
    mut commands: Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    refusals: &mut LoginRefusals,
) {
    refusals.0.count(LoginRefusal::UnexpectedPacket);
    con.kick(
        commands.entity(connection),
        Text::translate("disconnect.packetError", Vec::new()),
    );
}

#[derive(EntityEvent, Clone, Copy, Debug)]
struct EntryDue {
    #[event_target]
    connection: Entity,
}

fn on_configuration_ack(
    event: On<Received<ServerboundFinishConfiguration>>,
    mut connections: Query<(&mut ServerSideConnection, Option<&mut ConfigurationStep>)>,
    mut refusals: ResMut<LoginRefusals>,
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
        _ => refuse_out_of_step(commands, event.entity, &mut con, &mut refusals),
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
    mut refusals: ResMut<LoginRefusals>,
    mut commands: Commands,
) {
    let Ok((profile, &HostAnchorRef(own), mut con, step)) = connections.get_mut(due.connection)
    else {
        return;
    };
    let ready = joins.get(own).is_ok_and(|(placement, prepared)| {
        prepared.is_some_and(|prepared| prepared.is_for(placement.place()))
    });
    if *step != ConfigurationStep::Acknowledged || !ready {
        return;
    }
    let in_play = |connection| states.get(connection) == Ok(&ConnectionState::Game);
    if sessions.in_world(profile.id, Some(own), in_play) {
        refusals.0.count(LoginRefusal::Duplicate);
        con.kick(commands.entity(due.connection), duplicate_login_reason());
        return;
    }
    request_entry(commands, due.connection);
}

fn refuse_configuration_ack(
    event: On<Received<ServerboundConfigurationAcknowledged>>,
    mut connections: Query<&mut ServerSideConnection>,
    mut refusals: ResMut<LoginRefusals>,
    commands: Commands,
) {
    if let Ok(mut con) = connections.get_mut(event.entity) {
        refuse_out_of_step(commands, event.entity, &mut con, &mut refusals);
    }
}

fn prepare_joins() -> ScheduleConfigs<ScheduleSystem> {
    (
        request_joins,
        place_joins.run_if(resource_exists::<DimensionList>),
        finish_prepared_joins.run_if(on_message::<JoinPrepared>),
    )
        .chain()
}
