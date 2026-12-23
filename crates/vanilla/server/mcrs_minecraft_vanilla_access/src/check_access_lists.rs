use bevy_ecs::prelude::{Commands, Entity, On, Query, Res};
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_engine_access::{BanEntry, BanList, Whitelist};
use mcrs_minecraft_engine_bus::server_side_connection_event::{Auth, Login};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_shared::{GameProfile, OpList};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::uuid;
use mcrs_minecraft_text::Text;

pub(crate) type Connections<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut ServerSideConnection,
        &'static ConnectionState,
        &'static GameProfile,
    ),
>;

pub(crate) fn kick_where(
    connections: Connections,
    mut commands: Commands,
    cause: &str,
    reason: &Text,
    mut refused: impl FnMut(&GameProfile) -> bool,
) {
    for (connection, mut con, &state, profile) in connections {
        if state == ConnectionState::Configuration || !refused(profile) {
            continue;
        }
        tracing::info!(name = %profile.username, "disconnected: {cause}");
        con.kick(reason.clone());
        commands.entity(connection).remove::<ServerSideConnection>();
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

    fn ban(&self, id: &uuid::Uuid) -> Option<&BanEntry> {
        self.bans.active(id)
    }

    fn refusal_of(&self, connection: Entity, profiles: Query<&GameProfile>) -> Option<Text> {
        let profile = profiles.get(connection).ok()?;
        if let Some(ban) = self.ban(&profile.id) {
            tracing::info!(name = %profile.username, "login refused: banned");
            return Some(banned_reason(ban));
        }
        if !self.allows(&profile.id) {
            tracing::info!(name = %profile.username, "login refused: not whitelisted");
            return Some(not_whitelisted_reason());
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
    if let Some(reason) = check.refusal_of(auth.entity, profiles) {
        auth.refusal = Some(reason);
    }
}

pub(crate) fn check_login(mut login: On<Login>, profiles: Query<&GameProfile>, check: JoinCheck) {
    if let Some(reason) = check.refusal_of(login.entity, profiles) {
        login.refusal = Some(reason);
    }
}
