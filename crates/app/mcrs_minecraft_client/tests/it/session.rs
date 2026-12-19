use std::collections::BTreeMap;

use bevy::input::ButtonInput;
use bevy::prelude::*;
use bytes::Bytes;
use mcrs_minecraft_client::vanilla::VanillaAssets;
use mcrs_minecraft_client_camera::PlayerCamera;
use mcrs_minecraft_client_column::{Column, Columns, Dimension};
use mcrs_minecraft_client_column_cache::{ColumnCachePlugin, ColumnStore};
use mcrs_minecraft_client_session::{CurrentDimension, Player};
use mcrs_minecraft_client_sky::{SkyEnvironment, SkyPlugin};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_environment::{ClockTimeMarkers, WorldClock, WorldClocks};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_registries::jukebox_song::JukeboxSong;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{EntryRef, NameLookup, NameTable, ValueView, Values};
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundRespawn;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_receive::Received;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf, rl};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::ColumnLayout;

use crate::boot::{boot, receive_registries, received_id};

fn play_app() -> App {
    boot(|app| {
        app.add_plugins((
            ColumnCachePlugin::default(),
            SkyPlugin {
                ready: VanillaAssets::Ready,
            },
        ))
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ClearColor>()
        .insert_resource(WeatherLevel::default());
    })
}

fn reversed(registry: &'static str) -> impl FnOnce(&mut Received) {
    move |received| {
        received
            .registries
            .iter_mut()
            .find(|(sent, _)| sent.as_str() == registry)
            .unwrap_or_else(|| panic!("a server syncs {registry}"))
            .1
            .reverse();
    }
}

fn disc_song(table: &ItemTable) -> u16 {
    let disc = table
        .id(NameTable::Item, rl!("minecraft:music_disc_13"))
        .expect("the item corpus holds the first music disc");
    let template = ItemTemplate::new(Kind(disc), Count::ONE);
    let stack = StackWithTable::of_template(&template, table);
    let song = stack
        .value(ComponentType(
            DataComponentType::JukeboxPlayable.id().number(),
        ))
        .expect("a music disc names its song");
    let Ok(ValueView::Entry(EntryRef::Id(song))) = ValueView::of(song) else {
        panic!("the corpus names the song by reference");
    };
    u16::try_from(song).expect("a song id is a registry id")
}

fn dimension_type(app: &App, name: &str) -> Id<DimensionType> {
    received_id::<DimensionTypeFile>(app, name)
}

fn current(name: &str, dimension_type: Id<DimensionType>) -> CurrentDimension {
    CurrentDimension {
        key: ResourceKeyBuf::from_location(ResourceLocationBuf::read(name).unwrap()),
        dimension_type,
        is_flat: false,
    }
}

fn sky_key(app: &App) -> Option<String> {
    let environment = app.world().get_resource::<SkyEnvironment>()?;
    Some(format!("{:?}", environment.key()))
}

fn markers_by_clock(app: &App) -> BTreeMap<String, usize> {
    let clocks = app
        .world()
        .resource::<CurrentRegistries>()
        .registry::<WorldClock>()
        .unwrap();
    let markers = app.world().resource::<ClockTimeMarkers>();
    clocks
        .iter()
        .map(|(clock, name, _)| {
            let clock = Id::checked(clock.number(), clocks.len()).unwrap();
            (name.to_string(), markers.of_clock(clock).count())
        })
        .collect()
}

fn set_connection_state(app: &mut App, connection: Entity, state: ConnectionState) {
    *app.world_mut()
        .get_mut::<ConnectionState>(connection)
        .unwrap() = state;
    app.update();
}

fn receive_respawn(
    app: &mut App,
    connection: Entity,
    dimension: &str,
    dimension_type: Id<DimensionType>,
) {
    let packet = ClientboundRespawn {
        player_spawn_info: PlayerSpawnInfo::new(
            dimension_type,
            ResourceKeyBuf::from_location(ResourceLocationBuf::read(dimension).unwrap()),
            GameMode::Survival,
        ),
        data_to_keep: 0,
    };
    let mut bytes = Vec::new();
    packet.encode(&mut bytes).unwrap();
    app.world_mut()
        .trigger(mcrs_minecraft_engine_packet_events::Received::<
            ClientboundRespawn,
        >::new(connection, Bytes::from(bytes)));
    app.world_mut().flush();
    app.update();
}

fn column(extent: ColumnLayout) -> Column {
    Column::unlit(
        extent.min_section_y(),
        vec![None; extent.sections().get() as usize],
    )
}

const OVERWORLD_EXTENT: ColumnLayout = ColumnLayout::new(-4, 24).expect("a column extent");

fn overworld() -> Dimension {
    Dimension {
        name: "minecraft:overworld".to_owned(),
        extent: OVERWORLD_EXTENT,
        sky_light: true,
    }
}

struct Play {
    app: App,
    connection: Entity,
}

fn join(app: &mut App, connection: Entity) {
    receive_registries(app, connection, |_| {});
    let overworld_type = dimension_type(app, "minecraft:overworld");
    app.world_mut()
        .entity_mut(connection)
        .insert(current("minecraft:overworld", overworld_type));
    app.update();
}

fn in_play() -> Play {
    let mut app = play_app();
    app.world_mut()
        .spawn((PlayerCamera, GlobalTransform::from_xyz(0.0, 80.0, 0.0)));
    app.world_mut().spawn(Player);
    let connection = app.world_mut().spawn(ConnectionState::Game).id();
    join(&mut app, connection);

    let mut store = app.world_mut().resource_mut::<ColumnStore>();
    store.enter(overworld());
    store.insert(ColumnPos::new(0, 0), column(OVERWORLD_EXTENT));
    store.insert(ColumnPos::new(1, 0), column(OVERWORLD_EXTENT));
    app.update();
    Play { app, connection }
}

use mcrs_voxel::ColumnPos;

#[test]
fn entering_configuration_clears_the_play_world() {
    let Play {
        mut app,
        connection,
    } = in_play();
    let before = (
        app.world().resource::<Items>().len(),
        disc_song(app.world().resource::<ItemTable>()),
        markers_by_clock(&app),
        app.world().resource::<WorldClocks>().len(),
        sky_key(&app).expect("the sky is built in play"),
    );
    assert!(before.2.values().any(|count| *count > 0) && before.3 > 0);
    assert_eq!(app.world().resource::<ColumnStore>().len(), 2);

    set_connection_state(&mut app, connection, ConnectionState::Configuration);

    let world = app.world();
    let store = world.resource::<ColumnStore>();
    assert!(store.is_empty(), "the stored columns are gone");
    assert!(store.extent().is_none(), "and the dimension they sat in");
    assert!(world.get_resource::<SkyEnvironment>().is_none());
    assert!(world.get_resource::<Items>().is_none());
    assert!(world.get_resource::<ClockTimeMarkers>().is_none());
    assert!(world.resource::<WorldClocks>().is_empty());
    assert!(world.get::<CurrentDimension>(connection).is_none());

    let changed = world.resource_ref::<ColumnStore>().last_changed();
    set_connection_state(&mut app, connection, ConnectionState::Configuration);
    assert_eq!(
        app.world().resource_ref::<ColumnStore>().last_changed(),
        changed,
        "a client holding no columns writes none of its state"
    );

    app.update();
    app.update();
    assert!(
        app.world().get_resource::<Items>().is_none(),
        "the previous set is still there, but nothing is built from it again"
    );
    assert!(app.world().get_resource::<ClockTimeMarkers>().is_none());
    assert!(app.world().resource::<WorldClocks>().is_empty());

    set_connection_state(&mut app, connection, ConnectionState::Game);
    join(&mut app, connection);
    let after = (
        app.world().resource::<Items>().len(),
        disc_song(app.world().resource::<ItemTable>()),
        markers_by_clock(&app),
        app.world().resource::<WorldClocks>().len(),
        sky_key(&app).expect("the login names the dimension again"),
    );
    assert_eq!(
        after, before,
        "a set with the names of the one it replaced gives the tables of a fresh join"
    );
}

#[test]
fn a_respawn_into_another_dimension_replaces_the_client_world() {
    let Play {
        mut app,
        connection,
        ..
    } = in_play();
    let nether = dimension_type(&app, "minecraft:the_nether");
    let overworld_sky = sky_key(&app).unwrap();
    assert_eq!(app.world().resource::<ColumnStore>().len(), 2);

    receive_respawn(&mut app, connection, "minecraft:the_nether", nether);
    app.world_mut()
        .entity_mut(connection)
        .insert(current("minecraft:the_nether", nether));
    app.update();

    let store = app.world().resource::<ColumnStore>();
    assert!(
        store.is_empty(),
        "the overworld's columns are not the nether's"
    );
    assert_eq!(
        store.extent().map(|extent| extent.sections().get()),
        Some(16)
    );
    assert_ne!(
        sky_key(&app).unwrap(),
        overworld_sky,
        "the nether is drawn under its own sky"
    );

    app.world_mut().resource_mut::<ColumnStore>().insert(
        ColumnPos::new(3, 3),
        column(ColumnLayout::new(0, 16).expect("a column extent")),
    );
    receive_respawn(&mut app, connection, "minecraft:the_nether", nether);
    assert_eq!(
        app.world().resource::<ColumnStore>().len(),
        1,
        "a respawn into the same dimension keeps its columns"
    );
}

#[test]
fn the_session_registries_rebuild_the_item_table() {
    let mut app = boot(|_| {});
    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    app.update();
    assert!(app.world().get_resource::<Items>().is_none());

    receive_registries(&mut app, connection, |_| {});
    app.update();
    let song = |app: &App| received_id::<JukeboxSong>(app, "minecraft:13");
    let thirteen = song(&app);
    assert_eq!(
        disc_song(app.world().resource::<ItemTable>()),
        thirteen.number()
    );

    receive_registries(&mut app, connection, reversed("minecraft:jukebox_song"));
    app.update();
    let moved = song(&app);
    assert_ne!(moved, thirteen, "the reordered set numbers the song anew");
    assert_eq!(
        disc_song(app.world().resource::<ItemTable>()),
        moved.number(),
        "the item table follows the set that replaced the first"
    );
}

#[test]
fn the_clock_markers_follow_the_session_set() {
    let mut app = boot(|_| {});
    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    app.update();
    assert!(app.world().get_resource::<ClockTimeMarkers>().is_none());
    assert!(app.world().resource::<WorldClocks>().is_empty());

    let clock_id = |app: &App| received_id::<WorldClock>(app, "minecraft:overworld");
    let clock_count = |app: &App| {
        app.world()
            .resource::<CurrentRegistries>()
            .registry::<WorldClock>()
            .unwrap()
            .len()
    };
    receive_registries(&mut app, connection, |_| {});
    app.update();
    let overworld = clock_id(&app);
    let markers = markers_by_clock(&app);
    assert!(
        markers.values().any(|count| *count > 0),
        "the timelines declare time markers"
    );
    assert_eq!(
        app.world().resource::<WorldClocks>().len(),
        clock_count(&app)
    );

    receive_registries(&mut app, connection, reversed("minecraft:world_clock"));
    app.update();
    assert_ne!(
        clock_id(&app),
        overworld,
        "the reordered set numbers the clock anew"
    );
    assert_eq!(
        markers_by_clock(&app),
        markers,
        "each clock keeps its markers under its new number"
    );
    assert_eq!(
        app.world().resource::<WorldClocks>().len(),
        clock_count(&app)
    );
}
