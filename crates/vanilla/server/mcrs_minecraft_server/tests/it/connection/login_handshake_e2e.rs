use crate::mock_connection;

use bevy_app::{App, Update};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_bridge::{
    HostAnchorRef, OutboundQueue, bridge_outbound, dispatch_encode,
};
use mcrs_minecraft_engine_connection::InboundPacketRate;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::{DimSpawnMode, DimSpawnQueue, DimSpawnRequest};
use mcrs_minecraft_engine_login::configuration::ConfigurationStatePlugin;
use mcrs_minecraft_engine_login::login::LoginPlugin;
use mcrs_minecraft_engine_login::{ConfigurationStep, LoginState};
use mcrs_minecraft_engine_server::take_dim_outputs;
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerSpawn};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;

fn build_join_host_app() -> App {
    let mut app = crate::host_app::make_host_app();
    app.insert_resource(crate::support::dimension_list_with_extra());

    app.init_resource::<mcrs_minecraft_engine_connection::BridgeTelemetry>();
    app.init_resource::<mcrs_minecraft_engine_bridge::PendingConnections>();
    app.init_resource::<mcrs_minecraft_engine_bridge::BridgeFrames>();
    app.init_resource::<mcrs_minecraft_engine_connection::TickWake>();
    app.init_resource::<mcrs_minecraft_engine_session::PlayerSessionCounter>();
    app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    app.add_message::<InboundPlayerSpawn>();

    app.add_systems(Update, (bridge_outbound, dispatch_encode).chain());
    app.insert_resource(LoginMode::Offline);
    app.add_plugins(LoginPlugin::default());
    app.add_plugins(ConfigurationStatePlugin);

    app
}

#[test]
fn e2e_join_releases_joining_world() {
    let mut app = build_join_host_app();

    let (raw, mut rx) = mock_connection::make_mock_raw_connection();
    let connection_entity = app
        .world_mut()
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            OutboundQueue::default(),
            InboundPacketRate::default(),
        ))
        .id();

    app.world_mut().entity_mut(connection_entity).insert((
        GameProfile {
            id: Uuid::new_v4(),
            username: "e2e_join_test".into(),
            properties: ProfileProperties::default(),
        },
        LoginState::Accepted,
    ));
    app.update();

    let host_anchor = app
        .world()
        .entity(connection_entity)
        .get::<HostAnchorRef>()
        .copied()
        .expect("HostAnchorRef present after login")
        .0;

    crate::host_app::drive_to_playing(&mut app);
    app.world_mut()
        .resource_mut::<DimSpawnQueue>()
        .0
        .push(DimSpawnRequest {
            mode: DimSpawnMode::BeforeNextTick,
            dimension: mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into(),
            dimension_type: crate::support::dimension_type(
                mcrs_minecraft_dimension_key::dimension_type_keys::OVERWORLD,
            ),
        });
    crate::host_app::spawn_enqueued(&mut app);

    crate::host_app::start_preparation(&mut app, connection_entity);
    for _ in 0..3 {
        app.update();
        take_dim_outputs(app.world_mut());
    }
    assert_eq!(
        app.world().get::<ConfigurationStep>(connection_entity),
        Some(&ConfigurationStep::Finishing),
        "the dimension answers and the host ends the configuration"
    );
    while rx.try_recv().is_ok() {}
    crate::host_app::acknowledge_configuration(&mut app, connection_entity);

    for _ in 0..3 {
        app.update();
        take_dim_outputs(app.world_mut());
    }

    let place = app
        .world()
        .get::<SessionPlacement>(host_anchor)
        .expect("session present")
        .place();
    assert!(
        matches!(place, Place::InDim(_)),
        "the session must be attached to its dim after the full handoff round-trip, got {place:?}",
    );

    let blob = rx.try_recv().expect(
        "dispatch_encode must have sent at least one blob to the mock socket; \
                 play-login not delivered — 'Joining world' would hang",
    );
    assert!(
        !blob.is_empty(),
        "the blob reaching the mock socket must be non-empty (play-login bytes)",
    );
}
