use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use mcrs_engine_tile_delta::{EntityEvent, SubjectEvent};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_item_use::ActiveUse;
use mcrs_minecraft_engine_player::{PlayerRespawned, PlayerTrackerPlugin};
use mcrs_minecraft_engine_player_state::{PlayerSprinting, ShiftKey};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{
    HiddenPlayer, InboundPlayerDespawn, TileEvents, UnlistedPlayer,
};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_replication::{Listing, PlayerData, ReplicationData};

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
            ActiveUse::default(),
        ))
        .id()
}

fn run_events(app: &mut App) -> Vec<SubjectEvent<ReplicationData>> {
    app.update();
    let deltas = app.world_mut().resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .iter()
        .flat_map(|delta| delta.events.iter().cloned())
        .collect()
}

type Joined = (EntityId, Listing, Vec<SubjectEvent<ReplicationData>>);

fn joined(app: &mut App) -> Option<Joined> {
    let mut events = run_events(app).into_iter();
    match events.next()? {
        SubjectEvent {
            subject,
            event: EntityEvent::Spawn(ReplicationData::Player(PlayerData::Spawn(spawn))),
        } => Some((subject, spawn.listing, events.collect())),
        _ => None,
    }
}

fn event(subject: EntityId, event: EntityEvent<ReplicationData>) -> SubjectEvent<ReplicationData> {
    SubjectEvent { subject, event }
}

fn data(subject: EntityId, data: PlayerData) -> Vec<SubjectEvent<ReplicationData>> {
    vec![event(subject, EntityEvent::Data(data.into()))]
}

#[test]
fn a_change_of_the_marker_publishes_one_listing_of_that_player() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    let (id, listing, rest) = joined(&mut app).unwrap();
    assert_eq!((listing, rest), (Listing::Listed, Vec::new()));

    app.world_mut().entity_mut(player).insert(UnlistedPlayer);
    assert_eq!(
        run_events(&mut app),
        data(id, PlayerData::Listing(Listing::Unlisted))
    );
    assert_eq!(run_events(&mut app), Vec::new());

    app.world_mut()
        .entity_mut(player)
        .remove::<UnlistedPlayer>();
    assert_eq!(
        run_events(&mut app),
        data(id, PlayerData::Listing(Listing::Listed))
    );

    app.world_mut().entity_mut(player).insert(HiddenPlayer);
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Hide)]);
}

#[test]
fn a_player_that_joins_unlisted_spawns_unlisted() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    app.world_mut()
        .entity_mut(player)
        .insert((HiddenPlayer, UnlistedPlayer));
    let (id, listing, rest) = joined(&mut app).unwrap();
    assert_eq!(
        (listing, rest),
        (Listing::Unlisted, vec![event(id, EntityEvent::Hide)])
    );
}

#[test]
fn a_respawn_does_not_show_a_player_that_a_plugin_hid() {
    let (mut app, dimension) = test_app();
    let player = spawn_player(&mut app, dimension, 1);
    let (id, ..) = joined(&mut app).unwrap();
    app.world_mut().entity_mut(player).insert(HiddenPlayer);
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Hide)]);

    app.world_mut().write_message(PlayerRespawned { player });
    assert_eq!(run_events(&mut app), vec![event(id, EntityEvent::Respawn)]);
    assert_eq!(run_events(&mut app), Vec::new());
}
