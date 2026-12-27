use crate::host_app::{self, PlayServer};
use crate::mock_connection;

use bevy_math::{DVec3, Vec2};
use mcrs_minecraft_engine_bridge::{
    HostAnchorRef, SessionBundle, bridge_outbound, dispatch_encode,
};
use mcrs_minecraft_engine_bus::to;
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_player_flow::PersistedSnapshotExt;
use mcrs_minecraft_engine_session::{Place, PlayerSession, SessionPlacement};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerSpawn, PersistedSnapshot};
use mcrs_minecraft_profile::{ProfileProperties, Property};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerInfoUpdate;

fn property(name: &str, signature: Option<&str>) -> Property {
    Property {
        name: name.to_owned(),
        value: "e30=".to_owned(),
        signature: signature.map(str::to_owned),
    }
}

fn own_properties(
    server: &mut PlayServer,
    session: PlayerSession,
    profile: &GameProfile,
) -> Vec<Vec<Property>> {
    let snapshot = PersistedSnapshot::joining_player(DVec3::new(8.5, 64.0, 8.5), Vec2::ZERO, None);
    let dim = server.dim;
    let world = server.app.world_mut();
    let anchor = world
        .spawn((
            profile.clone(),
            SessionBundle::placed(session, SessionPlacement::new(Place::Joining(dim))),
        ))
        .id();
    world.spawn(HostAnchorRef(anchor));
    server.submit_to(
        server.dim,
        ToDim::Spawn(InboundPlayerSpawn {
            session,
            profile: profile.clone(),
            snapshot,
            dimensions: Vec::new().into(),
        }),
    );
    let packets = host_app::sent_to(session, server.ticks_all(3));

    let mut bridge = mock_connection::build_bridge_world();
    let (connection, mut outgoing) = mock_connection::spawn_mock_connection(&mut bridge);
    bridge.entity_mut(connection).insert(ConnectionState::Game);
    mock_connection::register_session(&mut bridge, session, connection);
    for packet in packets {
        bridge.write_message(to(session, packet));
    }
    mock_connection::run_system(&mut bridge, bridge_outbound);
    mock_connection::run_system(&mut bridge, dispatch_encode);

    mock_connection::received_frames(&mut outgoing)
        .iter()
        .filter(|frame| frame.id == ClientboundPlayerInfoUpdate::ID)
        .map(|frame| ClientboundPlayerInfoUpdate::decode(&mut &frame.body[..]).unwrap())
        .filter(|update| update.actions.add_player())
        .flat_map(|update| update.entries.into_owned())
        .filter(|entry| entry.player_uuid == profile.id)
        .map(|entry| entry.properties.into_owned())
        .collect()
}

#[test]
fn fwd_use_001_a_login_tells_the_player_the_properties_of_its_own_profile() {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    let cases = [
        vec![
            property("textures", Some("c2lnbmF0dXJl")),
            property("unsigned", None),
        ],
        Vec::new(),
    ];
    for (number, properties) in (1..).zip(cases) {
        let profile = GameProfile {
            id: Uuid::from_u128(number.into()),
            username: format!("Player{number}"),
            properties: ProfileProperties::encode(&properties).unwrap(),
        };
        assert_eq!(
            own_properties(&mut server, PlayerSession(number), &profile),
            [properties]
        );
    }
}
