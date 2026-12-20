use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion::{
    Body, BodyStart, LifelessStart, LivingStart, Rest, motion_row, spawn_server_body,
};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::BodyState;

pub fn spawn_moving(world: &mut World, entity_type: EntityType, position: DVec3) -> Entity {
    let body = BodyState {
        position,
        ..BodyState::default()
    };
    let start = body_start(entity_type, LifelessStart::new(body));
    let entity = world.spawn_empty().id();
    spawn_server_body(
        world.commands().entity(entity),
        EntityUuid::from_u128(7),
        entity_type,
        start,
    )
    .expect("the start follows the motion row of the type");
    world.flush();
    entity
}

#[must_use]
pub fn body_start(entity_type: EntityType, start: LifelessStart) -> BodyStart {
    match motion_row(entity_type) {
        Some(row) if row.category.is_living() => LivingStart {
            travel: start.travel,
            no_gravity: start.no_gravity,
            ..LivingStart::new(start.body)
        }
        .into(),
        _ => start.into(),
    }
}

#[must_use]
pub fn body_of(world: &World, entity: Entity) -> Option<BodyState> {
    world.get::<Body>(entity).map(|body| *body.state())
}

#[must_use]
pub fn rest_of(world: &World, entity: Entity) -> Option<RestState> {
    world.get::<Rest>(entity).map(|rest| *rest.state())
}
