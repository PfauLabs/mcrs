use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_entity::VelocityApproach;
use mcrs_minecraft_engine_entity::Velocity;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::Living;
use mcrs_minecraft_entity_visual_frame::TickVelocity;
use mcrs_minecraft_motion_state::Age;

use crate::{client_entity, drawing_app};

fn spawn_ticked(app: &mut App, kind: EntityType, velocity: DVec3) -> Entity {
    let mut age = Age::new(0);
    age.advance();
    spawn_aged(app, kind, velocity, age)
}

fn spawn_aged(app: &mut App, kind: EntityType, velocity: DVec3, age: Age) -> Entity {
    let entity = app
        .world_mut()
        .spawn((
            client_entity(kind, DVec3::ZERO),
            Living::new(0.0),
            age,
            Velocity(velocity),
        ))
        .id();
    if kind == EntityType::Player {
        app.world_mut()
            .entity_mut(entity)
            .insert(VelocityApproach::default());
    }
    app.world_mut().flush();
    entity
}

#[test]
fn a_player_starts_at_its_tracked_velocity_and_advances_only_when_it_ticks() {
    let start = DVec3::new(0.1, 0.0, 0.0);
    let next = DVec3::new(0.3, -0.2, 0.0);
    let mut app = drawing_app();
    let player = spawn_ticked(&mut app, EntityType::Player, start);
    let pig = spawn_ticked(&mut app, EntityType::Pig, start);
    let velocity = |app: &App| app.world().get::<TickVelocity>(player).copied();
    assert_eq!(velocity(&app), Some(TickVelocity::new(start)));
    assert_eq!(app.world().get::<TickVelocity>(pig), None);

    app.world_mut()
        .get_mut::<Velocity>(player)
        .expect("the player has a velocity")
        .0 = next;
    app.world_mut().run_schedule(FixedUpdate);
    let advanced = Some(TickVelocity {
        current: next,
        previous: start,
    });
    assert_eq!(velocity(&app), advanced);

    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        velocity(&app),
        advanced,
        "the age of the player did not change"
    );
}

#[test]
fn an_entity_inserted_with_an_age_above_zero_does_not_tick_in_its_spawn_frame() {
    let start = DVec3::new(0.1, 0.0, 0.0);
    let mut app = drawing_app();
    let player = spawn_aged(&mut app, EntityType::Player, start, Age::new(5));
    app.world_mut()
        .get_mut::<Velocity>(player)
        .expect("the player has a velocity")
        .0 = DVec3::new(0.3, -0.2, 0.0);
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(
        app.world().get::<TickVelocity>(player).copied(),
        Some(TickVelocity::new(start)),
        "an insert is not a tick"
    );
}
