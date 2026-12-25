use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{EntityCommands, Query, SystemParam};
use bevy_ecs::world::{EntityWorldMut, World};
use mcrs_minecraft_datapack::KnownPack;
use mcrs_minecraft_engine_bridge::{Departing, HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_bus::{PacketPayload, to};
use mcrs_minecraft_engine_connection::server_side_connection_event::{
    NotOffered, ResourcePackNotOffered,
};
use mcrs_minecraft_engine_connection::{ConnectionBuffers, ServerSideConnection};
use mcrs_minecraft_engine_session::{Place, PlayerSession, Session, SessionPlacement};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_protocol::common::ResourcePackPush;
use mcrs_minecraft_protocol::configuration::ClientboundResourcePackPush;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{ConnectionState, Encode, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound;
use mcrs_minecraft_registries::ClientPacks;
use mcrs_minecraft_text::Text;

#[derive(Debug, Default, Component, PartialEq, Eq, Clone, Copy)]
pub enum LoginState {
    #[default]
    Hello,
    AwaitingDeparture,
    Accepted,
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub enum ConfigurationStep {
    KnownPacks(Vec<KnownPack>),
    Registries(ClientPacks),
    ResourcePacks(PendingPacks),
    Preparing,
    Finishing,
    Acknowledged,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingPacks(Vec<Uuid>);

impl PendingPacks {
    pub(crate) fn push(&mut self, id: Uuid) {
        if !self.0.contains(&id) {
            self.0.push(id);
        }
    }

    pub(crate) fn settle(&mut self, id: Uuid) {
        self.0.retain(|pack| *pack != id);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub trait ResourcePackCommandsExt {
    fn offer_resource_pack(&mut self, pack: ResourcePackPush) -> &mut Self;
}

impl ResourcePackCommandsExt for EntityCommands<'_> {
    fn offer_resource_pack(&mut self, pack: ResourcePackPush) -> &mut Self {
        self.queue_silenced(move |connection: EntityWorldMut| {
            let entity = connection.id();
            offer_pack(connection.into_world_mut(), entity, pack);
        })
    }
}

pub(crate) fn offer_pack(world: &mut World, connection: Entity, pack: ResourcePackPush) {
    if world.get_entity(connection).is_err() {
        return;
    }
    let id = pack.id;
    if let Err(error) = pack.encode(&mut Vec::new()) {
        tracing::warn!(%id, "a resource pack does not encode: {error}");
        report_not_offered(world, connection, id, NotOffered::Invalid);
        return;
    }
    if let Some(mut step) = world.get_mut::<ConfigurationStep>(connection)
        && let ConfigurationStep::ResourcePacks(pending) = &mut *step
    {
        pending.push(id);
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

pub(crate) fn report_not_offered(
    world: &mut World,
    connection: Entity,
    id: Uuid,
    reason: NotOffered,
) {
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

pub(crate) fn duplicate_login_reason() -> Text {
    Text::translate("multiplayer.disconnect.duplicate_login", Vec::new())
}

pub(crate) struct KnownSession {
    pub(crate) anchor: Entity,
    pub(crate) session: PlayerSession,
    pub(crate) place: Place,
    pub(crate) connection: Option<Entity>,
}

#[derive(SystemParam)]
pub(crate) struct SessionsById<'w, 's> {
    anchors: Query<
        'w,
        's,
        (
            Entity,
            &'static Session,
            &'static GameProfile,
            &'static SessionPlacement,
            Option<&'static SessionConnection>,
        ),
    >,
    departing: Query<'w, 's, &'static Departing>,
}

impl SessionsById<'_, '_> {
    pub(crate) fn of(&self, id: Uuid) -> impl Iterator<Item = KnownSession> {
        self.anchors
            .iter()
            .filter(move |(_, _, profile, ..)| profile.id == id)
            .map(
                |(anchor, &Session(session), _, placement, connection)| KnownSession {
                    anchor,
                    session,
                    place: placement.place(),
                    connection: connection.map(SessionConnection::entity),
                },
            )
    }

    pub(crate) fn saving(&self, id: Uuid) -> bool {
        self.departing
            .iter()
            .any(|departing| departing.profile.id == id)
    }

    pub(crate) fn in_world(
        &self,
        id: Uuid,
        own: Option<Entity>,
        in_play: impl Fn(Entity) -> bool,
    ) -> bool {
        self.saving(id)
            || self.of(id).any(|known| {
                Some(known.anchor) != own
                    && (known.place.in_world() || known.connection.is_some_and(&in_play))
            })
    }
}
