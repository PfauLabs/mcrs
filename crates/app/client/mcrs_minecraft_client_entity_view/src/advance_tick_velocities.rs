use bevy::ecs::prelude::*;
use mcrs_minecraft_client_entity::TrackedVelocity;
use mcrs_minecraft_engine_entity_visual::ticked;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{Age, ClientEntity, Living};
use mcrs_minecraft_entity_visual_frame::TickVelocity;

pub(crate) fn add_tick_velocity(
    event: On<Add<TrackedVelocity>>,
    entities: Query<(&ClientEntity, &TrackedVelocity)>,
    mut commands: Commands,
) {
    let Ok((client, velocity)) = entities.get(event.entity) else {
        return;
    };
    if client.kind == EntityType::Player {
        commands
            .entity(event.entity)
            .insert_if_new(TickVelocity::new(velocity.value));
    }
}

pub(crate) fn advance_tick_velocities(
    mut entities: Populated<(Ref<Age>, &TrackedVelocity, &mut TickVelocity), With<Living>>,
) {
    for (age, velocity, mut tick_velocity) in &mut entities {
        if ticked(&age) {
            tick_velocity.advance(velocity.value);
        }
    }
}
