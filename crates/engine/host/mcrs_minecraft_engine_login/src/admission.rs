use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Query;
use bevy_ecs::query::Without;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, In, Res, ResMut, SystemParam};
use mcrs_minecraft_engine_bus::server_side_connection_event::Auth;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network_server::TokenBucket;
use mcrs_minecraft_protocol::{CompressionThreshold, ConnectionState, uuid};
use mcrs_minecraft_text::Text;

use crate::session_state::{LoginState, SessionsById, duplicate_login_reason};

#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct ChatSessionId(pub(crate) uuid::Uuid);

#[derive(Resource, Clone, Copy, Debug)]
pub struct NetworkCompressionThreshold(pub i32);

impl Default for NetworkCompressionThreshold {
    fn default() -> Self {
        Self(256)
    }
}

fn server_full_reason() -> Text {
    Text::translate("multiplayer.disconnect.server_full", Vec::new())
}

fn too_many_connections_reason() -> Text {
    Text::text("Too many connections from your address")
}

fn too_many_logins_reason() -> Text {
    Text::text("Too many logins from your address. Wait a few seconds and try again.")
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct JoinLimits {
    pub max_players: u32,
    pub per_ip: Option<u32>,
    pub join_rate: Option<JoinRate>,
}

impl Default for JoinLimits {
    fn default() -> Self {
        Self {
            max_players: 20,
            per_ip: Some(5),
            join_rate: Some(JoinRate {
                capacity: 3,
                period: Duration::from_secs(4),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinRate {
    pub capacity: u32,
    pub period: Duration,
}

#[derive(Resource, Default)]
pub(crate) struct JoinBuckets(HashMap<IpAddr, TokenBucket>);

pub(crate) fn admit_login(
    In(Auth {
        entity: connection,
        refusal,
    }): In<Auth>,
    mut logins: Query<(&mut ServerSideConnection, &GameProfile), Without<LoginState>>,
    mut admission: Admission,
) {
    let Ok((mut con, profile)) = logins.get_mut(connection) else {
        return;
    };
    match refusal {
        Some(reason) => {
            tracing::info!(name = %profile.username, "login refused: {reason:?}");
            refuse_login(admission.commands, connection, &mut con, reason);
        }
        None => admission.admit(connection, &mut con, profile),
    }
}

#[derive(SystemParam)]
pub(crate) struct LoginReplies<'w> {
    session_id: Res<'w, ChatSessionId>,
    compression: Res<'w, NetworkCompressionThreshold>,
}

impl LoginReplies<'_> {
    fn announce_compression(&self, con: &mut ServerSideConnection) {
        if self.compression.0 >= 0 {
            con.raw
                .announce_compression(CompressionThreshold(self.compression.0));
        }
    }

    pub(crate) fn finish(&self, con: &mut ServerSideConnection, profile: &GameProfile) {
        con.raw.finish_login(profile.into(), self.session_id.0);
    }
}

pub(crate) fn refuse_login(
    mut commands: Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    reason: Text,
) {
    con.kick(reason);
    commands
        .entity(connection)
        .remove::<(ServerSideConnection, GameProfile)>();
}

#[derive(SystemParam)]
pub(crate) struct Admission<'w, 's> {
    session_connections: Query<
        'w,
        's,
        (
            &'static mut ServerSideConnection,
            &'static ConnectionState,
            &'static LoginState,
            &'static GameProfile,
        ),
    >,
    sessions: SessionsById<'w, 's>,
    replies: LoginReplies<'w>,
    limits: Res<'w, JoinLimits>,
    join_buckets: ResMut<'w, JoinBuckets>,
    commands: Commands<'w, 's>,
}

impl Admission<'_, '_> {
    fn limit_refusal(&mut self, ip: IpAddr, id: uuid::Uuid) -> Option<Text> {
        let ip = ip.to_canonical();
        let joined = || {
            self.session_connections
                .iter()
                .filter(|(.., profile)| profile.id != id)
        };
        if joined().count() >= self.limits.max_players as usize {
            return Some(server_full_reason());
        }
        if ip.is_loopback() {
            return None;
        }
        if let Some(cap) = self.limits.per_ip {
            let from_ip = joined()
                .filter(|(con, ..)| con.remote_addr().ip().to_canonical() == ip)
                .count();
            if from_ip >= cap as usize {
                return Some(too_many_connections_reason());
            }
        }
        if let Some(rate) = self.limits.join_rate {
            let refill = 1.0 / rate.period.as_secs_f32();
            self.join_buckets
                .0
                .retain(|_, bucket| !bucket.is_full(rate.capacity, refill));
            let bucket = self
                .join_buckets
                .0
                .entry(ip)
                .or_insert_with(|| TokenBucket::new(rate.capacity));
            if !bucket.consume(rate.capacity, refill) {
                return Some(too_many_logins_reason());
            }
        }
        None
    }

    fn admit(&mut self, connection: Entity, con: &mut ServerSideConnection, profile: &GameProfile) {
        if let Some(reason) = self.limit_refusal(con.remote_addr().ip(), profile.id) {
            tracing::info!(name = %profile.username, "login refused: {reason:?}");
            refuse_login(self.commands.reborrow(), connection, con, reason);
            return;
        }
        tracing::debug!(?profile, "login hello");
        self.replies.announce_compression(con);
        let mut must_wait = self.sessions.saving(profile.id);
        for (_, place, other) in self.sessions.of(profile.id) {
            let other = other.and_then(|entity| {
                let (con, &state, ..) = self.session_connections.get_mut(entity).ok()?;
                Some((entity, con, state))
            });
            let in_play = matches!(other, Some((_, _, ConnectionState::Game)));
            if !place.in_world() && !in_play {
                continue;
            }
            must_wait = true;
            if let Some((other_connection, mut other, _)) = other {
                tracing::info!(name = %profile.username, "a new login under the same id ends the session");
                other.kick(duplicate_login_reason());
                self.commands
                    .entity(other_connection)
                    .remove::<ServerSideConnection>();
            }
        }
        if must_wait {
            self.commands
                .entity(connection)
                .insert(LoginState::AwaitingDeparture);
        } else {
            self.replies.finish(con, profile);
            self.commands
                .entity(connection)
                .insert(LoginState::Accepted);
        }
    }
}
