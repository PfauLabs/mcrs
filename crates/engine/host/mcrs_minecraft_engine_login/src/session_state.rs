use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Query, SystemParam};
use mcrs_minecraft_datapack::KnownPack;
use mcrs_minecraft_engine_bridge::{Departing, SessionConnection};
use mcrs_minecraft_engine_session::{Place, PlayerSession, Session, SessionPlacement};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_protocol::uuid;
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
    ResourcePacks { pending: Vec<uuid::Uuid> },
    Preparing,
    Finishing,
    Acknowledged,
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
    pub(crate) fn of(&self, id: uuid::Uuid) -> impl Iterator<Item = KnownSession> {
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

    pub(crate) fn saving(&self, id: uuid::Uuid) -> bool {
        self.departing
            .iter()
            .any(|departing| departing.profile.id == id)
    }

    pub(crate) fn in_world(
        &self,
        id: uuid::Uuid,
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
