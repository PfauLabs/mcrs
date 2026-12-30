use bevy_ecs::world::World;
use mcrs_minecraft_entity_kind::kind::insert_kind;
use mcrs_minecraft_entity_kind::{
    ClientMotion, FireImmune, HeadLimits, TrackingRange, TracksVelocity, UpdateInterval, has_kind,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[test]
fn each_type_with_a_kind_gets_the_values_of_its_type() {
    let mut world = World::new();
    for &entity_type in EntityType::ALL {
        let entity = world.spawn_empty().id();
        insert_kind(world.commands().entity(entity), entity_type);
        world.flush();
        let entity = world.entity(entity);
        assert_eq!(
            entity
                .get_components::<(
                    &EntityType,
                    &TrackingRange,
                    &UpdateInterval,
                    &TracksVelocity,
                    &ClientMotion,
                    &FireImmune,
                )>()
                .ok(),
            has_kind(entity_type).then_some((
                &entity_type,
                &TrackingRange::of(entity_type),
                &UpdateInterval::of(entity_type),
                &TracksVelocity::of(entity_type),
                &ClientMotion::of(entity_type),
                &FireImmune::of(entity_type),
            )),
            "{entity_type:?}"
        );
        assert_eq!(
            entity.get().copied(),
            HeadLimits::of(entity_type).filter(|_| has_kind(entity_type)),
            "{entity_type:?}"
        );
    }
}
