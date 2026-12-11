use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_entity::TrackedVelocity;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{Age, Living};
use mcrs_minecraft_entity_visual_frame::TickVelocity;

use crate::{client_entity, drawing_app};

fn spawn_ticked(app: &mut App, kind: EntityType, velocity: DVec3) -> Entity {
    let entity = app
        .world_mut()
        .spawn((
            client_entity(kind, DVec3::ZERO),
            Living::new(0.0),
            Age(1),
            TrackedVelocity::new(velocity),
        ))
        .id();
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
        .get_mut::<TrackedVelocity>(player)
        .expect("the player has a tracked velocity")
        .value = next;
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
