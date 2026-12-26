use bevy_app::{App, TaskPoolPlugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_math::DVec3;
use bevy_state::app::{AppExtStates, StatesPlugin};
use bevy_time::{Fixed, Time, TimePlugin};
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_bridge::SessionBundle;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_engine_dimension::{
    DimDespawnQueue, DimSpawnMode, DimSpawnQueue, DimSpawnRequest,
};
use mcrs_minecraft_engine_server::take_dim_outputs;
use mcrs_minecraft_engine_session::{Place, PlayerSessionCounter, SessionPlacement};
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn, InboundPlayerSpawn};
use mcrs_minecraft_protocol::uuid::Uuid;

use crate::support;

fn build_host_app() -> App {
    let mut app = App::new();
    app.add_plugins(TaskPoolPlugin {
        task_pool_options: bevy_app::TaskPoolOptions::with_num_threads(2),
    });
    crate::host_app::add_assets(&mut app);
    app.add_plugins(TimePlugin);
    app.insert_resource(Time::<Fixed>::from_hz(20.0));
    app.add_plugins(StatesPlugin);
    app.init_state::<AppState>();
    app.init_resource::<DimSpawnQueue>();
    app.init_resource::<DimDespawnQueue>();
    support::insert_registries(&mut app);

    app.init_resource::<PlayerSessionCounter>();
    app.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    app.add_plugins(mcrs_minecraft_engine_cells::DimCellsPlugin);
    app.add_plugins(mcrs_minecraft_engine_bridge::DimInputsPlugin);
    app.add_message::<OutboundPlayerPacket>();
    app.add_message::<InboundPlayerSpawn>();
    app.add_message::<InboundPlayerDespawn>();

    app
}

fn spawn_subapp(app: &mut App) -> Entity {
    crate::host_app::drive_to_playing(app);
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
    crate::host_app::spawn_enqueued(app);
    let mut q = app.world_mut().query::<(Entity, &DimSubAppHandle)>();
    let handles: Vec<Entity> = q.iter(app.world()).map(|(e, _)| e).collect();
    assert_eq!(handles.len(), 1, "expected exactly one DimSubAppHandle");
    handles[0]
}

#[test]
fn play_login_targets_host_anchor() {
    let mut app = build_host_app();
    let dim_label = spawn_subapp(&mut app);

    let host_anchor = app.world_mut().spawn_empty().id();
    let session = app
        .world_mut()
        .resource_mut::<PlayerSessionCounter>()
        .next(|_| false);
    app.world_mut()
        .entity_mut(host_anchor)
        .insert(SessionBundle::placed(
            session,
            SessionPlacement::new(Place::Joining(dim_label)),
        ));

    {
        use mcrs_minecraft_engine_channel::ToDim;
        use mcrs_minecraft_engine_player_flow::PersistedSnapshotExt;
        use mcrs_minecraft_engine_shared::PersistedSnapshot;
        use mcrs_minecraft_profile::ProfileProperties;
        let sent = app
            .world_mut()
            .resource_mut::<mcrs_minecraft_engine_bridge::DimInputs>()
            .send_control(
                dim_label,
                ToDim::Spawn(InboundPlayerSpawn {
                    session,
                    profile: GameProfile {
                        id: Uuid::new_v4(),
                        username: "target_test".into(),
                        properties: ProfileProperties::default(),
                    },
                    snapshot: PersistedSnapshot::joining_player(
                        DVec3::new(0.0, 64.0, 0.0),
                        bevy_math::Vec2::ZERO,
                        Some(crate::support::client_info_with_view_distance(12)),
                    ),
                    dimensions: Vec::new().into(),
                }),
            );
        assert!(sent, "the dimension takes input");
    }

    app.update();
    take_dim_outputs(app.world_mut());

    let packets: Vec<OutboundPlayerPacket> = app
        .world_mut()
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .collect();

    let login_pkt = packets
        .iter()
        .find(|p| matches!(&p.data, PacketPayload::PlayerLogin(_)))
        .expect("PlayerLogin packet must be present");

    match &login_pkt.target {
        PacketTarget::SinglePlayer(target) => {
            assert_eq!(
                *target, session,
                "PlayerLogin target must be the session, not an entity of either world"
            );
        }
        other => panic!("PlayerLogin target must be SinglePlayer(session), got {other:?}"),
    }
}

#[test]
fn the_login_lists_the_baked_dimensions_in_order() {
    let list = support::dimension_list_with_extra();
    let mut app = build_host_app();
    let dim_label = spawn_subapp(&mut app);

    let login = crate::host_app::join(&mut app, dim_label, list.keys().clone());
    let listed: Vec<&str> = login
        .dimensions
        .iter()
        .map(mcrs_minecraft_resource::ResourceKeyBuf::as_str)
        .collect();
    assert_eq!(
        listed,
        [
            "minecraft:overworld",
            "minecraft:the_nether",
            "minecraft:the_end",
            "test:extra"
        ]
    );
    assert_eq!(
        login.player_spawn_info.dimension.as_str(),
        "minecraft:overworld"
    );
}
