use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::DeferredWorld;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(on_insert = end_without_connection)]
#[relationship(relationship_target = EntryHolds)]
pub struct HoldsEntry(pub Entity);

#[derive(Component, Debug)]
#[relationship_target(relationship = HoldsEntry, linked_spawn)]
pub struct EntryHolds(Vec<Entity>);

fn end_without_connection(mut world: DeferredWorld<'_>, context: HookContext) {
    let connection = world.get::<HoldsEntry>(context.entity).map(|hold| hold.0);
    if connection.is_some_and(|connection| world.get_entity(connection).is_err()) {
        world.commands().entity(context.entity).try_despawn();
    }
}
