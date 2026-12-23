use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use mcrs_minecraft_engine_bridge::{
    DimInputs, DisconnectProtocolPlugin, HostAnchorRef, SessionBundle,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_channel::{DimClosed, ToDim};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::DimDespawnQueue;
use mcrs_minecraft_engine_edge::receive_dim_lifecycle;
use mcrs_minecraft_engine_session::{Place, PlayerSessionCounter, SessionPlacement};
use mcrs_minecraft_engine_shared::{
    GameProfile, InboundPlayerDespawn, InboundPlayerSpawn, player_display_name, presence_text,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{ConnectionState, Decode, game};
use mcrs_minecraft_text::{RawText, Text};

use crate::mock_connection;
use crate::support::session_count;

fn build_app(dim: Entity) -> App {
    let mut app = App::new();
    app.add_message::<InboundPlayerSpawn>();
    app.add_message::<InboundPlayerDespawn>();
    app.init_resource::<PlayerSessionCounter>();
    app.init_resource::<DimInputs>();
    app.init_resource::<DimDespawnQueue>();
    app.add_plugins(DisconnectProtocolPlugin);
    app.world_mut().resource_mut::<DimInputs>().insert(dim);
    app
}

fn connect(app: &mut App, place: Place) -> Entity {
    let session = app
        .world_mut()
        .resource_mut::<PlayerSessionCounter>()
        .next();
    let host_anchor = app
        .world_mut()
        .spawn(SessionBundle::placed(
            session,
            SessionPlacement::new(place, 0),
        ))
        .id();
    let (raw, _outgoing) = mock_connection::make_mock_raw_connection();
    app.world_mut()
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            HostAnchorRef(host_anchor),
        ))
        .id()
}

fn despawn_count(app: &App, dim: Entity) -> usize {
    app.world()
        .resource::<DimInputs>()
        .control(dim)
        .iter()
        .filter(|message| matches!(message, ToDim::Despawn(..)))
        .count()
}

#[test]
fn every_disconnect_of_a_mass_disconnect_is_cleaned_up_at_once() {
    let dim = Entity::from_raw_u32(900).unwrap();
    let mut app = build_app(dim);
    let connections: Vec<Entity> = (0..100)
        .map(|_| connect(&mut app, Place::InDim(dim)))
        .collect();

    for connection in connections {
        app.world_mut().despawn(connection);
    }

    assert_eq!(despawn_count(&app, dim), 100);
    assert_eq!(session_count(&mut app), 0, "every session is despawned");
}

#[test]
fn disconnect_while_joining_despawns_in_dimension_and_loses_session() {
    let dim = Entity::from_raw_u32(402).unwrap();
    let mut app = build_app(dim);
    let connection = connect(&mut app, Place::Joining(dim));

    app.world_mut().despawn(connection);

    assert_eq!(despawn_count(&app, dim), 1);
    assert_eq!(session_count(&mut app), 0, "the session is despawned");
}

#[test]
fn a_closed_dimension_disconnects_its_players_with_a_reason_and_announces_the_leave() {
    let dim = Entity::from_raw_u32(403).unwrap();
    for place in [Place::Joining(dim), Place::InDim(dim)] {
        let mut app = build_app(dim);
        app.add_message::<DimClosed>();
        let world = app.world_mut();
        let (mut raw, mut outgoing) = mock_connection::make_mock_raw_connection();
        mock_connection::bring_client_to(ConnectionState::Game, &mut raw, &mut outgoing);
        let connection = world
            .spawn(ServerSideConnection { raw: Box::new(raw) })
            .id();
        let (anchor, _) = mock_connection::register_player_at(world, connection, place);
        let profile = GameProfile {
            id: Uuid::from_u128(1),
            username: "leaver".into(),
            properties: Vec::new(),
        };
        world.entity_mut(anchor).insert(profile.clone());

        world.write_message(DimClosed { dim });
        receive_dim_lifecycle(world);

        assert!(world.get_entity(connection).is_err(), "{place:?}");
        let reasons: Vec<Text> = mock_connection::received_frames(&mut outgoing)
            .iter()
            .map(|frame| {
                game::ClientboundDisconnect::decode(&mut &frame.body[..])
                    .unwrap()
                    .reason
            })
            .collect();
        assert_eq!(reasons, [Text::text("The dimension closed.")], "{place:?}");
        let left = presence_text(
            player_display_name(&profile.username, profile.id),
            "multiplayer.player.left",
        );
        let sent: Vec<RawText> = world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .filter_map(|packet| match packet.data {
                PacketPayload::SystemChat(chat) => Some(chat.content),
                _ => None,
            })
            .collect();
        assert_eq!(sent, [RawText::from_text(&left).unwrap()], "{place:?}");
    }
}
