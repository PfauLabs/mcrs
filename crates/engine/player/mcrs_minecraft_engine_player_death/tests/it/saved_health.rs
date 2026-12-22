use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_damage::{Dying, Health, HealthRequest, InitialHealth, spawn_health};
use mcrs_minecraft_engine_dimension::WorldSave;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player::{HiddenPlayer, PlayerSignal, UnlistedPlayer};
use mcrs_minecraft_engine_player_death::PlayerDeathPlugin;
use mcrs_minecraft_engine_player_flow::{PlayerPersistencePlugin, load_player, write_player};
use mcrs_minecraft_engine_shared::{CaptureCause, GameProfile};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_player_file_fixtures::temp_world_dir;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_save::{PlayerDat, read_player_dat, write_player_dat};

fn health(app: &mut App, player: Entity) -> Option<(f32, bool)> {
    app.world_mut().run_schedule(FixedUpdate);
    let world = app.world();
    let health = world.get::<Health>(player)?.state().health;
    Some((health, !world.entity(player).contains::<Dying>()))
}

#[test]
fn a_joining_player_takes_the_saved_health_and_a_save_writes_the_change() {
    let dir = temp_world_dir().unwrap();
    let id = Uuid::from_u128(0x7);
    let mut dat = PlayerDat::default();
    dat.root.child_tags.clear();
    dat.root.put("Health", NbtTag::Float(7.0));
    write_player_dat(&dir, id, &dat).unwrap();

    let mut app = App::new();
    app.add_plugins((PlayerPersistencePlugin, PlayerDeathPlugin))
        .insert_resource(WorldSave(dir.clone()));
    let profile = GameProfile {
        id,
        username: "hurt".to_owned(),
        properties: Vec::new(),
    };
    let player = app
        .world_mut()
        .spawn((Player, profile, Transform::default()))
        .id();
    load_player(app.world_mut(), player);

    assert_eq!(
        health(&mut app, player),
        Some((7.0, true)),
        "a joining player takes the health of its player file and stays alive above zero"
    );

    app.world_mut()
        .write_message(HealthRequest::set(player, 3.5));
    health(&mut app, player);
    write_player(app.world_mut(), player, CaptureCause::Autosave);
    let saved = read_player_dat(&dir, id).unwrap().unwrap();
    assert_eq!(
        saved.get("Health"),
        Some(&NbtTag::Float(3.5)),
        "a save writes the health the player has at that moment"
    );
    assert_eq!(
        saved.get("DeathTime"),
        Some(&NbtTag::Short(0)),
        "a living player saves a death time of zero"
    );

    let newcomer = GameProfile {
        id: Uuid::from_u128(0x8),
        username: "new".to_owned(),
        properties: Vec::new(),
    };
    let newcomer = app
        .world_mut()
        .spawn((Player, newcomer, Transform::default()))
        .id();
    load_player(app.world_mut(), newcomer);
    assert_eq!(
        health(&mut app, newcomer),
        Some((20.0, true)),
        "a player without a player file starts at the maximum health"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_saved_health_outside_the_valid_range_loads_as_the_maximum_health() {
    let dir = temp_world_dir().unwrap();
    let mut app = App::new();
    app.add_plugins((PlayerPersistencePlugin, PlayerDeathPlugin))
        .insert_resource(WorldSave(dir.clone()));
    let cases = [
        (0x10, f32::NAN, "a health that is not a number"),
        (0x11, f32::INFINITY, "an infinite health"),
        (0x12, 1.0e6, "a health above the maximum"),
    ];
    for (raw_id, saved_health, case) in cases {
        let id = Uuid::from_u128(raw_id);
        let mut dat = PlayerDat::default();
        dat.root.child_tags.clear();
        dat.root.put("Health", NbtTag::Float(saved_health));
        write_player_dat(&dir, id, &dat).unwrap();
        let profile = GameProfile {
            id,
            username: "edge".to_owned(),
            properties: Vec::new(),
        };
        let player = app
            .world_mut()
            .spawn((Player, profile, Transform::default()))
            .id();
        load_player(app.world_mut(), player);
        assert_eq!(
            health(&mut app, player),
            Some((20.0, true)),
            "{case} loads as the maximum health of a player"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_dead_saved_player_loads_dying_and_its_death_time_counts_on() {
    let dir = temp_world_dir().unwrap();
    let id = Uuid::from_u128(0x20);
    let mut dat = PlayerDat::default();
    dat.root.child_tags.clear();
    dat.root.put("Health", NbtTag::Float(0.0));
    dat.root.put("DeathTime", NbtTag::Short(5));
    write_player_dat(&dir, id, &dat).unwrap();
    let mut app = App::new();
    app.add_plugins((PlayerPersistencePlugin, PlayerDeathPlugin))
        .insert_resource(WorldSave(dir.clone()))
        .add_message::<PlayerSignal>();
    let profile = GameProfile {
        id,
        username: "dead".to_owned(),
        properties: Vec::new(),
    };
    let player = app
        .world_mut()
        .spawn((Player, profile, Transform::default()))
        .id();
    load_player(app.world_mut(), player);

    assert_eq!(health(&mut app, player), Some((0.0, false)));
    let death_time = app
        .world()
        .get::<Dying>(player)
        .map(|dying| (dying.state().death_time, dying.died()));
    assert_eq!(
        death_time,
        Some((6, true)),
        "the saved death time goes on counting from the value of the save"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn corpse_removal_hides_a_dead_player_without_unlisting_it() {
    let dir = temp_world_dir().unwrap();
    let id = Uuid::from_u128(0x21);
    let mut dat = PlayerDat::default();
    dat.root.child_tags.clear();
    dat.root.put("Health", NbtTag::Float(0.0));
    dat.root.put("DeathTime", NbtTag::Short(19));
    write_player_dat(&dir, id, &dat).unwrap();
    let mut app = App::new();
    app.add_plugins((PlayerPersistencePlugin, PlayerDeathPlugin))
        .insert_resource(WorldSave(dir.clone()))
        .add_message::<PlayerSignal>();
    let profile = GameProfile {
        id,
        username: "dead".to_owned(),
        properties: Vec::new(),
    };
    let player = app
        .world_mut()
        .spawn((Player, profile, Transform::default()))
        .id();
    load_player(app.world_mut(), player);

    assert_eq!(health(&mut app, player), Some((0.0, false)));
    assert!(app.world().entity(player).contains::<HiddenPlayer>());
    assert!(!app.world().entity(player).contains::<UnlistedPlayer>());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_entity_that_becomes_a_player_keeps_the_health_it_has() {
    let mut app = App::new();
    app.add_plugins(PlayerDeathPlugin);
    let entity = app.world_mut().spawn(Transform::default()).id();
    let world = app.world_mut();
    spawn_health(world.commands().entity(entity), InitialHealth::new(7.0));
    world.flush();
    world.entity_mut(entity).insert(Player);
    world.flush();
    assert_eq!(
        world
            .get::<Health>(entity)
            .map(|health| health.state().health),
        Some(7.0),
        "the health of a player spawn does not replace the health the entity has"
    );
}
