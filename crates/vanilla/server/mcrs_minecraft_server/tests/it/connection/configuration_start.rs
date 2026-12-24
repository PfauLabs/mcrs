use crate::mock_connection;
use crate::support::known_packs;

use bevy_app::{App, Update};
use bevy_state::app::{AppExtStates, StatesPlugin};
use bevy_state::prelude::NextState;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_login::ConfigurationStep;
use mcrs_minecraft_engine_login::configuration::{ServerBrand, start_configuration};
use mcrs_minecraft_engine_registries::EnabledFeatures;
use mcrs_minecraft_network::identity;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::common::ClientboundPayload;
use mcrs_minecraft_protocol::configuration::{
    ClientboundCustomPayload, ClientboundSelectKnownPacks, ClientboundUpdateEnabledFeatures,
};

fn enabled_features() -> EnabledFeatures {
    EnabledFeatures(vec!["minecraft:vanilla".parse().unwrap()])
}

#[test]
fn a_connection_that_reaches_configuration_while_loading_waits_for_the_registries() {
    let mut app = App::new();
    app.add_plugins(StatesPlugin)
        .init_state::<AppState>()
        .insert_resource(known_packs())
        .insert_resource(enabled_features())
        .init_resource::<ServerBrand>()
        .add_systems(Update, start_configuration());
    let (raw, _outgoing) = mock_connection::make_mock_raw_connection();
    let connection = app
        .world_mut()
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            ConnectionState::Configuration,
        ))
        .id();

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingDataPack);
    app.update();
    app.update();
    assert!(
        !app.world()
            .entity(connection)
            .contains::<ConfigurationStep>()
    );

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    app.update();
    assert!(
        app.world()
            .entity(connection)
            .contains::<ConfigurationStep>()
    );
}

#[test]
fn the_first_configuration_frame_is_the_brand() {
    let mut app = App::new();
    app.add_plugins(StatesPlugin)
        .init_state::<AppState>()
        .insert_resource(known_packs())
        .insert_resource(enabled_features())
        .init_resource::<ServerBrand>()
        .add_systems(Update, start_configuration());
    let (raw, mut outgoing) = mock_connection::make_mock_raw_connection();
    let connection = app
        .world_mut()
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            ConnectionState::Configuration,
        ))
        .id();
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Playing);
    app.update();
    app.update();

    let mut con = app
        .world_mut()
        .get_mut::<ServerSideConnection>(connection)
        .unwrap();
    con.raw.flush().unwrap();
    let frames = crate::mock_connection::received_frames(&mut outgoing);

    let ids: Vec<i32> = frames.iter().map(|frame| frame.id).collect();
    assert_eq!(
        ids,
        [
            ClientboundCustomPayload::ID,
            ClientboundUpdateEnabledFeatures::ID,
            ClientboundSelectKnownPacks::ID
        ]
    );
    let ClientboundPayload::Brand(brand) =
        ClientboundPayload::decode(&mut &frames[0].body[..]).unwrap()
    else {
        panic!("the first payload is not a brand");
    };
    assert_eq!(brand.brand, identity::BRAND);
    let features = ClientboundUpdateEnabledFeatures::decode(&mut &frames[1].body[..]).unwrap();
    assert_eq!(
        features
            .features
            .iter()
            .map(|feature| feature.to_buf())
            .collect::<Vec<_>>(),
        enabled_features().0
    );
    assert!(
        app.world()
            .entity(connection)
            .contains::<ConfigurationStep>()
    );
}
