use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::io::AssetSourceId;
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Commands, Component, On};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_client_column::Columns;
use mcrs_minecraft_client_column_cache::{ColumnCachePlugin, ColumnStore};
use mcrs_minecraft_client_connection::{ClientNetworkPlugin, JoinRequest};
use mcrs_minecraft_client_player::ClientPlayerPlugin;
use mcrs_minecraft_client_session::{
    ChunkCacheCenter, ChunkCacheRadius, ClientRegistriesPlugin, CurrentDimension, GAME_CLIENTBOUND,
    JoinedGame, PlayerViewPlugin,
};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::RegistryValue;
use mcrs_minecraft_resource_id::Id;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

pub const JOIN_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Component)]
pub struct Teleported;

fn on_player_position(event: On<Received<ClientboundPlayerPosition>>, mut commands: Commands) {
    if event.packet().is_some() {
        commands.entity(event.entity).insert(Teleported);
    }
}

pub fn joining_client(server: SocketAddr, view_distance: u8) -> App {
    let mut client = App::new();
    client.add_plugins(ClientNetworkPlugin {
        holds_vanilla_pack: true,
        play: Some(GAME_CLIENTBOUND),
        account: None,
    });
    client.add_plugins((
        ColumnCachePlugin::default(),
        PlayerViewPlugin,
        ClientPlayerPlugin,
    ));
    client.add_observer(on_player_position);
    add_client_registries(&mut client);
    client.finish();
    client.cleanup();
    client.world_mut().write_message(JoinRequest {
        server,
        username: "mcrs_test".to_owned(),
        profile_id: None,
        view_distance,
    });
    client
}

fn add_client_registries(client: &mut App) {
    let assets = std::path::Path::new("assets").display().to_string();
    client
        .add_plugins(TaskPoolPlugin::default())
        .register_asset_source(
            AssetSourceId::Default,
            mcrs_minecraft_client_session::asset_source(&mcrs_minecraft_assets::packs::PackRoots {
                assets: assets.clone(),
                vanilla: mcrs_minecraft_client_jar::vanilla_dir()
                    .expect("the vanilla data pack is installed")
                    .to_owned(),
            }),
        )
        .add_plugins(AssetPlugin {
            file_path: assets,
            watch_for_changes_override: Some(false),
            ..Default::default()
        })
        .add_plugins(ClientRegistriesPlugin {
            local_corpus: Some(mcrs_minecraft_registry_fixtures::test_packs()),
            defer_definitions: false,
        });
}

pub fn drive_client_until_joined(
    client: &mut App,
    awaits_columns: bool,
) -> Option<bevy_ecs::entity::Entity> {
    let deadline = Instant::now() + JOIN_TIMEOUT;

    while Instant::now() < deadline {
        client.update();

        let world = client.world_mut();
        let mut connections = world.query::<(bevy_ecs::entity::Entity, &ConnectionState)>();
        let Some((entity, state)) = connections.iter(world).next() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        if *state != ConnectionState::Game {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }

        let joined = world.get::<JoinedGame>(entity).is_some();
        let positioned = world.get::<Teleported>(entity).is_some();
        let centred = world.get::<ChunkCacheCenter>(entity).is_some();
        let radius = world.get::<ChunkCacheRadius>(entity).is_some();
        let chunks = !awaits_columns || !world.resource::<ColumnStore>().is_empty();
        if joined && positioned && centred && radius && chunks {
            return Some(entity);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

pub fn assert_session_registries(client: &App, connection: Entity) {
    let world = client.world();
    let registries = world.resource::<CurrentRegistries>();

    let biomes = registries
        .registry::<BiomeFile>()
        .expect("the session holds the biome registry");
    assert!(!biomes.is_empty(), "the biome registry arrived empty");
    assert!(
        biomes
            .values()
            .iter()
            .any(|biome| biome.effects.water_color.is_some()),
        "no biome carries a water colour"
    );
    for (registry, tagged) in [
        (
            "minecraft:block",
            registries.tags::<Block>().map(|tags| tags.iter().count()),
        ),
        (
            "minecraft:worldgen/biome",
            registries
                .tags::<<BiomeFile as RegistryValue>::Registry>()
                .map(|tags| tags.iter().count()),
        ),
    ] {
        assert!(
            tagged.is_some_and(|count| count > 0),
            "the tags of {registry} arrived empty"
        );
    }

    let current = world
        .get::<CurrentDimension>(connection)
        .expect("the login named the dimension the player is in");
    let dimension_types = registries
        .registry::<DimensionTypeFile>()
        .expect("the session holds the dimension types");
    let dimension_type = Id::checked(current.dimension_type.number(), dimension_types.len())
        .and_then(|id| dimension_types.get(id))
        .expect("the login names a dimension type of the session");
    let extent = world
        .resource::<ColumnStore>()
        .extent()
        .expect("the store holds the extent of the dimension");
    assert_eq!(
        extent.sections().get() * 16,
        dimension_type.height,
        "the column height is the dimension type's"
    );
    assert_eq!(
        extent.min_section_y() * 16,
        dimension_type.min_y,
        "the column floor is the dimension type's"
    );
}
