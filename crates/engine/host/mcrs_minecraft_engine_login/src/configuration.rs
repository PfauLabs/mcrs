use crate::admission_request::request_entry;
use crate::join_sources::{EntrySnapshot, PreparedJoin, place_joins, request_joins, send_entries};
use crate::login::NetworkCompressionThreshold;
use crate::registry_records::RegistryRecords;
use crate::session_state::{ConfigurationStep, SessionsById, duplicate_login_reason};
use bevy_app::{App, AppExit, Plugin, Update};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{
    Changed, Commands, Component, Entity, Mut, On, Query, ResMut, Resource, With, Without,
    any_with_component, on_message, resource_exists,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleConfigs};
use bevy_ecs::system::ScheduleSystem;
use bevy_ecs::system::{EntityCommands, Local, Res};
use bevy_ecs::world::{EntityWorldMut, World};
use bevy_state::prelude::in_state;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_bridge::{HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_bus::{DisconnectCause, PacketPayload, to};
use mcrs_minecraft_engine_channel::JoinPrepared;
use mcrs_minecraft_engine_connection::server_side_connection_event::{
    NotOffered, OfferResourcePacks, ResourcePackAnswered, ResourcePackNotOffered, ResourcePackOffer,
};
use mcrs_minecraft_engine_connection::{
    ConnectionBuffers, NetworkSet, PreGame, PreGamePass, ServerSideConnection, TickWake,
    add_pre_game_pass,
};
use mcrs_minecraft_engine_dimension::DimensionList;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_registries::{EnabledFeatures, KnownPacks};
use mcrs_minecraft_engine_session::{PlayerSession, Session, SessionAnchors, SessionPlacement};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network::identity;
use mcrs_minecraft_protocol::common::Brand;
use mcrs_minecraft_protocol::common::{ClientboundPayload, ResourcePack, ResourcePackPush};
use mcrs_minecraft_protocol::configuration::KnownPack;
use mcrs_minecraft_protocol::configuration::{
    ClientboundCustomPayload, ClientboundFinishConfiguration,
};
use mcrs_minecraft_protocol::configuration::{
    ClientboundResourcePackPush, ServerboundFinishConfiguration, ServerboundResourcePack,
    ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::configuration::{
    ClientboundSelectKnownPacks, ClientboundUpdateEnabledFeatures,
};
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{ConnectionState, Encode, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound;
use mcrs_minecraft_protocol_serverbound::serverbound;
use mcrs_minecraft_registries::{ClientPacks, CurrentRegistries};
use mcrs_minecraft_text::Text;
use std::mem;
use tracing::{debug, error};

pub struct ConfigurationStatePlugin;

impl Plugin for ConfigurationStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetworkCompressionThreshold>();
        app.init_resource::<ServerBrand>();
        add_pre_game_pass(app);
        app.add_systems(
            PreGamePass,
            (
                start_configuration().in_set(NetworkSet::StartConfiguration),
                prepare_joins().in_set(NetworkSet::PrepareJoins),
            ),
        );
        app.add_observer(on_known_packs_response);
        app.add_observer(on_configuration_answer);
        app.add_observer(on_play_answer);
        app.add_observer(on_configuration_ack);
        app.add_observer(begin_entry);
        app.add_observer(refuse_configuration_ack);
        app.add_message::<JoinPrepared>();
        app.add_systems(
            Update,
            send_entries
                .run_if(resource_exists::<DimensionList>)
                .run_if(any_with_component::<EntrySnapshot>)
                .after(crate::login::end_slow_logins),
        );
    }

    fn finish(&self, app: &mut App) {
        let world = app.world_mut();
        let threshold = world
            .resource::<NetworkCompressionThreshold>()
            .announced()
            .unwrap_or_default();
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
pub struct ServerBrand(pub &'static str);

impl Default for ServerBrand {
    fn default() -> Self {
        Self(identity::BRAND)
    }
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
        (
            With<PreGame>,
            Changed<ConnectionState>,
            Without<ConfigurationStep>,
        ),
    >,
    brand: Res<ServerBrand>,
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
            Brand { brand: brand.0 },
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
        con.raw.send_written();
        commands
            .entity(entity)
            .try_insert(ConfigurationStep::KnownPacks(offered));
    }
}

fn on_known_packs_response(
    event: On<Received<ServerboundSelectKnownPacks<'static>>>,
    mut connections: Query<(&mut ServerSideConnection, Option<&mut ConfigurationStep>)>,
    mut commands: Commands,
) {
    let Ok((mut con, step)) = connections.get_mut(event.entity) else {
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

    let packs = negotiated(offered, &packs_response.known_packs);
    step.set_if_neq(ConfigurationStep::Registries(packs));
}

fn any_waits_for_registries(steps: Query<&ConfigurationStep>) -> bool {
    steps
        .iter()
        .any(|step| matches!(step, ConfigurationStep::Registries(_)))
}

fn send_registries(
    mut registries: ResMut<RegistryRecords>,
    mut connections: Query<(Entity, &mut ServerSideConnection, &ConfigurationStep)>,
    wake: Res<TickWake>,
    mut commands: Commands,
) {
    registries.finish_prepared();
    for (connection, mut con, step) in &mut connections {
        let ConfigurationStep::Registries(packs) = *step else {
            continue;
        };
        match con.raw.append_prepared(|transform, threshold| {
            registries.install(transform, threshold, packs, &wake)
        }) {
            Ok(true) => {
                con.raw.send_written();
                start_resource_pack_step(commands.entity(connection));
            }
            Ok(false) => {}
            Err(error) => debug!("the registries are not sent: {error}"),
        }
    }
}

pub trait ResourcePackCommandsExt {
    fn offer_resource_pack(&mut self, pack: ResourcePackPush) -> &mut Self;

    fn stop_awaiting_resource_pack(&mut self, id: Uuid) -> &mut Self;
}

impl ResourcePackCommandsExt for EntityCommands<'_> {
    fn offer_resource_pack(&mut self, pack: ResourcePackPush) -> &mut Self {
        self.queue_silenced(move |connection: EntityWorldMut| {
            hold_step(connection, |world, connection| {
                offer_pack(world, connection, pack);
            });
        })
    }

    fn stop_awaiting_resource_pack(&mut self, id: Uuid) -> &mut Self {
        self.queue_silenced(move |connection: EntityWorldMut| {
            hold_step(connection, |world, connection| {
                if take_awaited(world, connection, id) {
                    forget_pending(world, connection, id);
                }
            });
        })
    }
}

#[derive(Component, Default)]
struct ResourcePackStep {
    awaited: Vec<Uuid>,
    held: bool,
}

fn hold_step(mut connection: EntityWorldMut, work: impl FnOnce(&mut World, Entity)) {
    let holds = connection
        .get_mut::<ResourcePackStep>()
        .is_some_and(|mut step| !mem::replace(&mut step.held, true));
    let entity = connection.id();
    let world = connection.into_world_mut();
    work(world, entity);
    if holds {
        release_step(world, entity);
    }
}

fn release_step(world: &mut World, connection: Entity) {
    let settled = pending_packs(world, connection).is_some_and(|pending| pending.is_empty());
    let Ok(mut connection) = world.get_entity_mut(connection) else {
        return;
    };
    if settled {
        connection.remove::<ResourcePackStep>();
        connection.insert(ConfigurationStep::Preparing);
    } else if let Some(step) = connection.get_mut::<ResourcePackStep>() {
        step.map_unchanged(|step| &mut step.held).set_if_neq(false);
    }
}

fn start_resource_pack_step(mut connection: EntityCommands) {
    connection.queue_silenced(|mut connection: EntityWorldMut| {
        connection.insert((
            ConfigurationStep::ResourcePacks {
                pending: Vec::new(),
            },
            ResourcePackStep::default(),
        ));
        hold_step(connection, offer_first_packs);
    });
}

fn offer_first_packs(world: &mut World, connection: Entity) {
    let mut offer = OfferResourcePacks {
        entity: connection,
        packs: Vec::new(),
        awaited: Vec::new(),
    };
    world.trigger_ref(&mut offer);
    world.flush();
    let OfferResourcePacks { packs, awaited, .. } = offer;
    let Some(mut step) = world.get_mut::<ResourcePackStep>(connection) else {
        return;
    };
    step.awaited.clone_from(&awaited);
    if let Some(pending) = pending_packs(world, connection) {
        pending.extend(awaited);
    }
    let (packs, repeated) = in_send_order(packs);
    for id in repeated {
        report_not_offered(world, connection, id, NotOffered::SameId);
    }
    for pack in packs {
        offer_pack(world, connection, pack);
    }
}

fn in_send_order(mut offers: Vec<ResourcePackOffer>) -> (Vec<ResourcePackPush>, Vec<Uuid>) {
    offers.sort_by_key(|offer| (offer.priority, offer.pack.id));
    let mut packs: Vec<ResourcePackPush> = Vec::with_capacity(offers.len());
    let mut repeated = Vec::new();
    for ResourcePackOffer { pack, .. } in offers {
        packs.retain(|earlier| {
            let repeats = earlier.id == pack.id;
            if repeats {
                repeated.push(pack.id);
            }
            !repeats
        });
        packs.push(pack);
    }
    (packs, repeated)
}

fn offer_pack(world: &mut World, connection: Entity, pack: ResourcePackPush) {
    let id = pack.id;
    if let Err(error) = pack.encode(&mut Vec::new()) {
        tracing::warn!(%id, "a resource pack does not encode: {error}");
        report_not_offered(world, connection, id, NotOffered::Invalid);
        return;
    }
    take_awaited(world, connection, id);
    if let Some(pending) = pending_packs(world, connection) {
        if !pending.contains(&id) {
            pending.push(id);
        }
        if let Some(mut con) = world.get_mut::<ServerSideConnection>(connection) {
            con.raw
                .writer(&mut ConnectionBuffers::default())
                .write_packet(&ClientboundResourcePackPush(pack));
            con.raw.send_written();
        }
        return;
    }
    let push = PacketPayload::ResourcePackPush(clientbound::ClientboundResourcePackPush(pack));
    match session_in_game(world, connection) {
        Some(session) => {
            world.write_message(to(session, push));
        }
        None => report_not_offered(world, connection, id, NotOffered::NoOpenStep),
    }
}

fn session_in_game(world: &World, connection: Entity) -> Option<PlayerSession> {
    if world.get::<ConnectionState>(connection) != Some(&ConnectionState::Game) {
        return None;
    }
    let &HostAnchorRef(anchor) = world.get(connection)?;
    world.get::<SessionPlacement>(anchor)?.place().attached()?;
    let &Session(session) = world.get(anchor)?;
    Some(session)
}

fn report_not_offered(world: &mut World, connection: Entity, id: Uuid, reason: NotOffered) {
    if world.get_entity(connection).is_err() {
        return;
    }
    tracing::warn!(%id, ?reason, "a resource pack was not offered");
    world.trigger(ResourcePackNotOffered {
        entity: connection,
        id,
        reason,
    });
    world.flush();
}

fn pending_packs(world: &mut World, connection: Entity) -> Option<&mut Vec<Uuid>> {
    let step = world.get_mut::<ConfigurationStep>(connection)?.into_inner();
    match step {
        ConfigurationStep::ResourcePacks { pending } => Some(pending),
        _ => None,
    }
}

fn take_awaited(world: &mut World, connection: Entity, id: Uuid) -> bool {
    let Some(mut step) = world.get_mut::<ResourcePackStep>(connection) else {
        return false;
    };
    let before = step.awaited.len();
    step.awaited.retain(|pack| *pack != id);
    step.awaited.len() < before
}

fn is_awaited(world: &World, connection: Entity, id: Uuid) -> bool {
    world
        .get::<ResourcePackStep>(connection)
        .is_some_and(|step| step.awaited.contains(&id))
}

fn forget_pending(world: &mut World, connection: Entity, id: Uuid) {
    if let Some(pending) = pending_packs(world, connection) {
        pending.retain(|pack| *pack != id);
    }
}

fn on_configuration_answer(event: On<Received<ServerboundResourcePack>>, commands: Commands) {
    if let Some(ServerboundResourcePack(answer)) = event.packet() {
        report_answer(
            commands,
            event.entity,
            answer,
            ConnectionState::Configuration,
        );
    }
}

fn on_play_answer(event: On<Received<serverbound::ServerboundResourcePack>>, commands: Commands) {
    if let Some(serverbound::ServerboundResourcePack(answer)) = event.packet() {
        report_answer(commands, event.entity, answer, ConnectionState::Game);
    }
}

fn report_answer(
    mut commands: Commands,
    connection: Entity,
    ResourcePack { id, status }: ResourcePack,
    state: ConnectionState,
) {
    commands
        .entity(connection)
        .queue_silenced(move |connection: EntityWorldMut| {
            hold_step(connection, |world, connection| {
                if status.is_final() && !is_awaited(world, connection, id) {
                    forget_pending(world, connection, id);
                }
                world.trigger(ResourcePackAnswered {
                    entity: connection,
                    id,
                    status,
                    state,
                });
                world.flush();
            });
        });
}

fn finish(
    con: &mut ServerSideConnection,
    buffers: &mut ConnectionBuffers,
    mut step: Mut<ConfigurationStep>,
) {
    con.raw
        .writer(buffers)
        .write_packet(&ClientboundFinishConfiguration);
    con.raw.send_written();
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

fn refuse_out_of_step(mut commands: Commands, connection: Entity, con: &mut ServerSideConnection) {
    con.kick(
        commands.entity(connection),
        DisconnectCause::UnexpectedPacket,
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
        prepared.is_some_and(|prepared| prepared.is_for(placement.place()))
    });
    if *step != ConfigurationStep::Acknowledged || !ready {
        return;
    }
    let in_play = |connection| states.get(connection) == Ok(&ConnectionState::Game);
    if sessions.in_world(profile.id, Some(own), in_play) {
        con.kick(
            commands.entity(due.connection),
            DisconnectCause::DuplicateLogin,
            duplicate_login_reason(),
        );
        return;
    }
    request_entry(commands, due.connection);
}

fn refuse_configuration_ack(
    event: On<Received<ServerboundConfigurationAcknowledged>>,
    mut connections: Query<&mut ServerSideConnection>,
    commands: Commands,
) {
    if let Ok(mut con) = connections.get_mut(event.entity) {
        refuse_out_of_step(commands, event.entity, &mut con);
    }
}

fn prepare_joins() -> ScheduleConfigs<ScheduleSystem> {
    (
        send_registries.run_if(any_waits_for_registries),
        request_joins,
        place_joins.run_if(resource_exists::<DimensionList>),
        finish_prepared_joins.run_if(on_message::<JoinPrepared>),
    )
        .chain()
}
