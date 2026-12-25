use bevy_ecs::lifecycle::Insert;
use bevy_ecs::prelude::{On, Query, Res, ResMut, Resource};
use mcrs_minecraft_engine_bridge::HostAnchorRef;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_shared::{GameProfile, OpList, OpListEntry};
use mcrs_minecraft_network::Peer;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServerProfile {
    Local,
    #[default]
    Public,
}

pub(crate) fn is_loopback(peer: Peer) -> bool {
    peer.known_ip().is_some_and(|ip| ip.is_loopback())
}

pub(crate) fn grant_loopback_ops(
    accepted: On<Insert<HostAnchorRef>>,
    profile_setting: Res<ServerProfile>,
    connections: Query<(&ServerSideConnection, &GameProfile)>,
    mut ops: ResMut<OpList>,
) {
    if *profile_setting != ServerProfile::Local {
        return;
    }
    let Ok((connection, profile)) = connections.get(accepted.event().entity) else {
        return;
    };
    if !is_loopback(connection.peer()) {
        return;
    }
    if ops.grant_loopback(OpListEntry::owner(profile.id, profile.username.clone())) {
        tracing::info!(name = %profile.username, "a loopback join makes the player an operator");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::login::LoginPlugin;
    use bevy_app::App;
    use bevy_ecs::entity::Entity;
    use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
    use mcrs_minecraft_engine_connection::LoginMode;
    use mcrs_minecraft_engine_packet_events::Received;
    use mcrs_minecraft_engine_session::PlayerSessionCounter;
    use mcrs_minecraft_engine_shared::PlayerOpLevel;
    use mcrs_minecraft_network::RawConnection;
    use mcrs_minecraft_profile::offline_player_uuid;
    use mcrs_minecraft_protocol::ConnectionState;
    use mcrs_minecraft_protocol::login::ServerboundHello;
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_protocol::{Bounded, Encode};

    use std::net::IpAddr;

    const LISTED: &str = "Listed";

    pub(crate) fn server(profile: Option<ServerProfile>) -> App {
        let mut app = App::new();
        app.insert_resource(LoginMode::Offline);
        app.add_plugins(LoginPlugin::default());
        app.init_resource::<PlayerSessionCounter>();
        app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
        app.add_message::<OutboundPlayerPacket>();
        if let Some(profile) = profile {
            app.insert_resource(profile);
        }
        app.insert_resource(OpList::new([OpListEntry {
            level: 2,
            ..OpListEntry::owner(offline_player_uuid(LISTED), LISTED.to_owned())
        }]));
        app
    }

    pub(crate) fn hello(app: &mut App, peer: Peer, username: &str) -> Entity {
        let (mut raw, _outgoing, _inbound) = RawConnection::new_for_test_full(16);
        raw.set_peer(peer);
        let connection = app
            .world_mut()
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                ConnectionState::Login,
            ))
            .id();
        let mut data = Vec::new();
        ServerboundHello {
            username: Bounded(username),
            profile_id: Uuid::nil(),
        }
        .encode(&mut data)
        .unwrap();
        app.world_mut()
            .trigger(Received::<ServerboundHello<'static>>::new(
                connection,
                data.into(),
            ));
        app.world_mut().flush();
        connection
    }

    fn op_of(app: &mut App, peer: Peer, username: &str) -> Option<OpListEntry> {
        let connection = hello(app, peer, username);
        let id = app.world().get::<GameProfile>(connection).unwrap().id;
        app.world().resource::<OpList>().get(&id).cloned()
    }

    fn hello_from(app: &mut App, address: &str, username: &str) -> Option<OpListEntry> {
        op_of(app, Peer::Known(address.parse().unwrap()), username)
    }

    #[test]
    fn loop_grant_001_loopback_join_on_local_makes_an_owner() {
        let mut app = server(Some(ServerProfile::Local));
        let op = hello_from(&mut app, "127.0.0.1:50000", "Local").unwrap();
        assert_eq!(op.level, PlayerOpLevel::MAX);
        assert!(!op.bypasses_player_limit);
    }

    #[test]
    fn loop_grant_001_a_loopback_join_of_a_listed_player_keeps_its_entry() {
        let mut app = server(Some(ServerProfile::Local));
        let op = hello_from(&mut app, "127.0.0.1:50000", LISTED).unwrap();
        assert_eq!(op.level, 2);
    }

    #[test]
    fn loop_grant_002_a_loopback_join_on_public_makes_no_operator() {
        let mut app = server(Some(ServerProfile::Public));
        assert_eq!(hello_from(&mut app, "127.0.0.1:50000", "Local"), None);
    }

    #[test]
    fn loop_grant_002_a_listed_player_on_public_has_the_level_of_its_entry() {
        let mut app = server(Some(ServerProfile::Public));
        let op = hello_from(&mut app, "127.0.0.1:50000", LISTED).unwrap();
        assert_eq!(op.level, 2);
    }

    #[test]
    fn loop_addr_001_v6_loopback_and_mapped_v4_loopback_count_on_local() {
        let mut app = server(Some(ServerProfile::Local));
        for (address, name) in [
            ("[::1]:50000", "Six"),
            ("[::ffff:127.0.0.1]:50000", "Mapped"),
        ] {
            let op = hello_from(&mut app, address, name);
            assert_eq!(op.map(|op| op.level), Some(PlayerOpLevel::MAX), "{address}");
        }
    }

    #[test]
    fn loop_grant_001_a_remote_join_on_local_makes_no_operator() {
        let mut app = server(Some(ServerProfile::Local));
        assert_eq!(hello_from(&mut app, "192.168.1.20:50000", "Remote"), None);
    }

    #[test]
    fn loop_addr_001_a_player_behind_a_loopback_proxy_is_no_operator() {
        let mut app = server(Some(ServerProfile::Local));
        let proxy = Peer::BehindProxy("127.0.0.1:50000".parse().unwrap());
        assert_eq!(op_of(&mut app, proxy, "Proxied"), None);
    }

    #[test]
    fn loop_cfg_001_the_default_profile_makes_no_operator() {
        let mut app = server(None);
        assert_eq!(hello_from(&mut app, "127.0.0.1:50000", "Local"), None);
    }

    #[test]
    fn loopback_covers_the_v4_block_v6_and_mapped_v4_only() {
        let known = |ip: &str| Peer::Known((ip.parse::<IpAddr>().unwrap(), 0).into());
        for local in ["127.0.0.1", "127.255.0.9", "::1", "::ffff:127.0.0.1"] {
            assert!(is_loopback(known(local)), "{local}");
        }
        for remote in [
            "192.168.1.2",
            "10.0.0.1",
            "::",
            "0.0.0.0",
            "::ffff:10.0.0.1",
            "fe80::1",
        ] {
            assert!(!is_loopback(known(remote)), "{remote}");
        }
    }
}
