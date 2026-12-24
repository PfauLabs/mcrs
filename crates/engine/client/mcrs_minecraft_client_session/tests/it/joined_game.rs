use bevy::app::App;
use bevy::prelude::{DetectChanges, Entity};
use mcrs_minecraft_client_session::{CurrentDimension, JoinSettings, JoinedGamePlugin, WorldSpawn};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::{GameMode, OptGameMode};
use mcrs_minecraft_protocol::{Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLogin, ClientboundRespawn, ClientboundSetDefaultSpawnPosition,
};
use mcrs_minecraft_protocol_field::GlobalPos;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::BlockPos;

fn encode(packet: &impl Encode) -> bytes::Bytes {
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    out.into()
}

fn dim_key(name: &str) -> ResourceKeyBuf<Dimension> {
    ResourceKeyBuf::from_location(ResourceLocationBuf::read(name).unwrap())
}

fn dim_type(registries: &mcrs_minecraft_registries::Registries, name: &str) -> Id<DimensionType> {
    let loc = ResourceLocationBuf::read(name).unwrap();
    registries
        .registry::<DimensionTypeFile>()
        .unwrap()
        .by_name(&loc)
        .unwrap()
}

fn spawn_info(
    dimension_type_id: Id<DimensionType>,
    dimension: ResourceKeyBuf<Dimension>,
    last_depth_location: Option<GlobalPos>,
    sea_level: i32,
) -> PlayerSpawnInfo {
    PlayerSpawnInfo {
        dimension_type_id,
        dimension,
        game_mode: GameMode::Survival,
        prev_game_mode: OptGameMode(Some(GameMode::Survival)),
        is_flat: false,
        last_depth_location,
        portal_cooldown: VarInt(0),
        sea_level: VarInt(sea_level),
    }
}

fn send_set_spawn(app: &mut App, connection: Entity, pos: GlobalPos) {
    app.world_mut()
        .trigger(Received::<ClientboundSetDefaultSpawnPosition>::new(
            connection,
            encode(&ClientboundSetDefaultSpawnPosition {
                pos,
                yaw: 90.0,
                pitch: 0.0,
            }),
        ));
    app.world_mut().flush();
}

fn send_respawn(app: &mut App, connection: Entity, info: PlayerSpawnInfo) {
    app.world_mut().trigger(Received::<ClientboundRespawn>::new(
        connection,
        encode(&ClientboundRespawn {
            player_spawn_info: info,
            data_to_keep: KeptPlayerData::new(),
        }),
    ));
    app.world_mut().flush();
}

fn session_app() -> (App, Entity, Id<DimensionType>, Id<DimensionType>) {
    let registries = test_registries().clone();
    let overworld_type = dim_type(&registries, "minecraft:overworld");
    let nether_type = dim_type(&registries, "minecraft:the_nether");
    let mut app = App::new();
    app.insert_resource(CurrentRegistries::new(registries))
        .add_plugins(JoinedGamePlugin);
    let connection = app.world_mut().spawn_empty().id();
    (app, connection, overworld_type, nether_type)
}

#[test]
fn login_spawn_position_and_respawn_update_world_spawn_and_last_death_location() {
    let (mut app, connection, overworld_type, nether_type) = session_app();
    let overworld = dim_key("minecraft:overworld");
    let nether = dim_key("minecraft:the_nether");

    let login = ClientboundLogin {
        player_id: 1,
        hardcore: false,
        dimensions: vec![overworld.clone(), nether.clone()],
        max_players: VarInt(20),
        chunk_radius: VarInt(8),
        simulation_distance: VarInt(8),
        reduced_debug_info: false,
        show_death_screen: true,
        do_limited_crafting: false,
        player_spawn_info: spawn_info(overworld_type, overworld.clone(), None, 63),
        online_mode: false,
        enforces_secure_chat: false,
    };
    app.world_mut().trigger(Received::<ClientboundLogin>::new(
        connection,
        encode(&login),
    ));
    app.world_mut().flush();
    assert_eq!(
        app.world().get::<WorldSpawn>(connection),
        Some(&WorldSpawn(GlobalPos {
            dimension: overworld.clone(),
            pos: BlockPos::new(8, 64, 8),
        }))
    );

    let new_spawn = GlobalPos {
        dimension: overworld.clone(),
        pos: BlockPos::new(12, 70, -4),
    };
    send_set_spawn(&mut app, connection, new_spawn.clone());
    let spawn_changed = app
        .world()
        .entity(connection)
        .get_ref::<WorldSpawn>()
        .unwrap()
        .last_changed();
    assert_eq!(
        app.world().get::<WorldSpawn>(connection),
        Some(&WorldSpawn(new_spawn.clone()))
    );
    send_set_spawn(&mut app, connection, new_spawn.clone());
    assert_eq!(
        app.world()
            .entity(connection)
            .get_ref::<WorldSpawn>()
            .unwrap()
            .last_changed(),
        spawn_changed
    );

    let death_pos = GlobalPos {
        dimension: overworld.clone(),
        pos: BlockPos::new(-5, 65, 9),
    };
    let same_dim_spawn = spawn_info(overworld_type, overworld, Some(death_pos.clone()), 63);
    send_respawn(&mut app, connection, same_dim_spawn.clone());
    assert_eq!(
        app.world().get::<JoinSettings>(connection).unwrap().spawn,
        same_dim_spawn
    );
    assert_eq!(
        app.world().get::<WorldSpawn>(connection),
        Some(&WorldSpawn(new_spawn.clone()))
    );

    app.world_mut()
        .get_mut::<WeatherLevel>(connection)
        .unwrap()
        .rain = 0.75;
    let cross_dim_spawn = spawn_info(nether_type, nether.clone(), Some(death_pos), 32);
    send_respawn(&mut app, connection, cross_dim_spawn.clone());
    assert_eq!(
        app.world().get::<CurrentDimension>(connection),
        Some(&CurrentDimension {
            key: nether,
            dimension_type: nether_type,
            is_flat: false,
        })
    );
    assert_eq!(
        app.world().get::<JoinSettings>(connection).unwrap().spawn,
        cross_dim_spawn
    );
    assert_eq!(
        app.world().get::<WeatherLevel>(connection).unwrap().rain,
        0.0
    );
    assert_eq!(
        app.world().get::<WorldSpawn>(connection),
        Some(&WorldSpawn(new_spawn))
    );
}
