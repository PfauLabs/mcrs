use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player::{HiddenPlayer, PlayerTrackerPlugin, UnlistedPlayer};
use mcrs_minecraft_engine_player_state::{PlayerSprinting, ShiftKey};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{InboundPlayerDespawn, Listing, Replicated, TileEvents};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_replication::{PlayerData, ReplicationData};

fn test_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((TimePlugin, PlayerTrackerPlugin))
        .add_message::<InboundPlayerDespawn>()
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.update();
    let dimension = app
        .world_mut()
        .spawn(DimensionTypeConfig::new(-64, 384))
        .id();
    (app, dimension)
}

fn spawn_player(app: &mut App, dimension: Entity, session: u64) -> Entity {
    app.world_mut()
        .spawn((
            Player,
            Owner(PlayerSession(session)),
            Transform::default(),
            InDimension(dimension),
            Pose::Standing,
            ShiftKey::default(),
            PlayerSprinting::default(),
        ))
        .id()
}

fn run_events(app: &mut App) -> Vec<EventKind> {
    app.update();
    let deltas = app.world_mut().resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .iter()
        .flat_map(|delta| delta.events.iter())
        .map(|subject| match &subject.event {
            EntityEvent::Spawn(ReplicationData::Player(PlayerData::Spawn(_))) => EventKind::Spawn,
            EntityEvent::Data(ReplicationData::Player(PlayerData::Hide)) => EventKind::Hide,
            EntityEvent::Data(ReplicationData::Player(PlayerData::Show)) => EventKind::Show,
            EntityEvent::Data(ReplicationData::Player(PlayerData::Unlist)) => EventKind::Unlist,
            EntityEvent::Data(ReplicationData::Player(PlayerData::List)) => EventKind::List,
            other => EventKind::Other(format!("{other:?}")),
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum EventKind {
    Spawn,
    Hide,
    Show,
    Unlist,
    List,
    Other(String),
}

#[test]
fn publish_player_tiles_emits_unlist_and_list_on_toggle_and_join() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);

    assert_eq!(run_events(&mut app), vec![EventKind::Spawn]);
    assert_eq!(
        app.world().get::<Replicated>(player).map(|r| r.listing),
        Some(Listing::Listed)
    );

    app.world_mut().entity_mut(player).insert(UnlistedPlayer);
    assert_eq!(run_events(&mut app), vec![EventKind::Unlist]);
    assert_eq!(
        app.world().get::<Replicated>(player).map(|r| r.listing),
        Some(Listing::Unlisted)
    );
    assert_eq!(run_events(&mut app), Vec::<EventKind>::new());

    app.world_mut()
        .entity_mut(player)
        .remove::<UnlistedPlayer>();
    assert_eq!(run_events(&mut app), vec![EventKind::List]);
    assert_eq!(
        app.world().get::<Replicated>(player).map(|r| r.listing),
        Some(Listing::Listed)
    );

    app.world_mut().entity_mut(player).insert(HiddenPlayer);
    assert_eq!(run_events(&mut app), vec![EventKind::Hide]);
    assert_eq!(
        app.world().get::<Replicated>(player).map(|r| r.listing),
        Some(Listing::Listed)
    );
}

#[test]
fn publish_player_tiles_emits_unlist_and_hide_in_the_join_tick() {
    let (mut app, dimension) = test_app();
    let unlisted_visible = spawn_player(&mut app, dimension, 1);
    app.world_mut()
        .entity_mut(unlisted_visible)
        .insert(UnlistedPlayer);
    assert_eq!(
        run_events(&mut app),
        vec![EventKind::Spawn, EventKind::Unlist]
    );

    let unlisted_hidden = spawn_player(&mut app, dimension, 2);
    app.world_mut()
        .entity_mut(unlisted_hidden)
        .insert((HiddenPlayer, UnlistedPlayer));
    assert_eq!(
        run_events(&mut app),
        vec![EventKind::Spawn, EventKind::Hide, EventKind::Unlist]
    );
    assert_eq!(
        app.world()
            .get::<Replicated>(unlisted_hidden)
            .map(|r| r.listing),
        Some(Listing::Unlisted)
    );
}
