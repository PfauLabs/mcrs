use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion::{BodyStart, Kinematics, Rest, spawn_server_entity};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::BodyState;

pub fn spawn_moving(world: &mut World, entity_type: EntityType, position: DVec3) -> Entity {
    let entity = world.spawn_empty().id();
    spawn_server_entity(
        world.commands().entity(entity),
        EntityUuid::from_u128(7),
        entity_type,
        mob_start(position),
    );
    world.flush();
    entity
}

#[must_use]
pub fn mob_start(position: DVec3) -> BodyStart {
    BodyStart::new(BodyState {
        position,
        ..BodyState::default()
    })
}

#[must_use]
pub fn moving_state(world: &World, entity: Entity) -> Option<BodyState> {
    let held = world.get_entity(entity).ok()?;
    held.get_components::<Kinematics>()
        .ok()
        .map(|kinematics| kinematics.state())
}

#[must_use]
pub fn rest_of(world: &World, entity: Entity) -> Option<RestState> {
    world.get::<Rest>(entity).map(|rest| *rest.state())
}
