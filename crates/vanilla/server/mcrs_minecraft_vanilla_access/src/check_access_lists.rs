use bevy_ecs::prelude::{Entity, MessageWriter, On, Query, Res, With};
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_engine_access::{BanEntry, BanList, Whitelist};
use mcrs_minecraft_engine_bridge::HostAnchorRef;
use mcrs_minecraft_engine_bus::{DisconnectCause, OutboundPlayerPacket, disconnect};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::server_side_connection_event::{Auth, Login, LoginRefusal};
use mcrs_minecraft_engine_session::Session;
use mcrs_minecraft_engine_shared::{GameProfile, OpList};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::uuid;
use mcrs_minecraft_text::Text;

#[derive(SystemParam)]
pub(crate) struct OnlinePlayers<'w, 's> {
    connections: Query<
        'w,
        's,
        (
            &'static HostAnchorRef,
            &'static ConnectionState,
            &'static GameProfile,
        ),
        With<ServerSideConnection>,
    >,
    sessions: Query<'w, 's, &'static Session>,
    packets: MessageWriter<'w, OutboundPlayerPacket>,
}

impl OnlinePlayers<'_, '_> {
    pub(crate) fn disconnect_where(
        &mut self,
        cause: DisconnectCause,
        reason: &Text,
        mut refused: impl FnMut(&GameProfile) -> bool,
    ) {
        for (&HostAnchorRef(anchor), &state, profile) in &self.connections {
            if state == ConnectionState::Configuration || !refused(profile) {
                continue;
            }
            let Ok(&Session(session)) = self.sessions.get(anchor) else {
                continue;
            };
            tracing::info!(name = %profile.username, "disconnected: {cause:?}");
            self.packets
                .write(disconnect(session, cause, reason.clone()));
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct JoinCheck<'w> {
    bans: Res<'w, BanList>,
    whitelist: Res<'w, Whitelist>,
    ops: Res<'w, OpList>,
}

impl JoinCheck<'_> {
    fn allows(&self, id: &uuid::Uuid) -> bool {
        self.whitelist.allows(id) || self.ops.get(id).is_some()
    }

    fn refusal_of(
        &self,
        connection: Entity,
        profiles: Query<&GameProfile>,
    ) -> Option<LoginRefusal> {
        let profile = profiles.get(connection).ok()?;
        if let Some(ban) = self.bans.active(&profile.id) {
            return Some(LoginRefusal {
                cause: DisconnectCause::Banned,
                reason: banned_reason(ban),
            });
        }
        if !self.allows(&profile.id) {
            return Some(LoginRefusal {
                cause: DisconnectCause::NotWhitelisted,
                reason: not_whitelisted_reason(),
            });
        }
        None
    }
}

fn banned_reason(entry: &BanEntry) -> Text {
    let reason = match &entry.reason {
        Some(reason) => Text::text(reason.clone()),
        None => Text::translate("multiplayer.disconnect.banned.reason.default", Vec::new()),
    };
    let mut text = Text::translate("multiplayer.disconnect.banned.reason", vec![reason]);
    if let Some(expiration) = entry.expiration_text() {
        text.extra.push(Text::translate(
            "multiplayer.disconnect.banned.expiration",
            vec![Text::text(expiration)],
        ));
    }
    text
}

pub(crate) fn not_whitelisted_reason() -> Text {
    Text::translate("multiplayer.disconnect.not_whitelisted", Vec::new())
}

pub(crate) fn check_auth(mut auth: On<Auth>, profiles: Query<&GameProfile>, check: JoinCheck) {
    if let Some(refusal) = check.refusal_of(auth.entity, profiles) {
        auth.refusal = Some(refusal);
    }
}

pub(crate) fn check_login(mut login: On<Login>, profiles: Query<&GameProfile>, check: JoinCheck) {
    if let Some(refusal) = check.refusal_of(login.entity, profiles) {
        login.refusal = Some(refusal);
    }
}
