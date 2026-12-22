use bevy_ecs::component::{Component, ComponentId};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Res, ResMut};
use bevy_ecs::world::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryChange {
    pub entity: Entity,
    pub component: ComponentId,
}

#[derive(Resource, Debug, Default)]
pub struct EntryChanges {
    queue: Vec<EntryChange>,
    observed: Vec<ComponentId>,
}

impl EntryChanges {
    pub(crate) fn push(&mut self, change: EntryChange) {
        self.queue.push(change);
    }

    pub fn take_by_entity(&mut self, mut take: impl FnMut(Entity, &[EntryChange])) {
        self.queue.sort_unstable();
        self.queue.dedup();
        for changes in self
            .queue
            .chunk_by(|left, right| left.entity == right.entity)
        {
            if let Some(first) = changes.first() {
                take(first.entity, changes);
            }
        }
        self.queue.clear();
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
#[must_use]
pub fn entries_changed(changes: Res<EntryChanges>) -> bool {
    !changes.queue.is_empty()
}

pub(crate) fn queue_changes<C: Component>(world: &mut World) -> ComponentId {
    let component = world.register_component::<C>();
    let mut changes = world.get_resource_or_init::<EntryChanges>();
    if changes.observed.contains(&component) {
        return component;
    }
    changes.observed.push(component);
    world.add_observer(
        move |insert: On<Insert<C>>, mut changes: ResMut<EntryChanges>| {
            changes.push(EntryChange {
                entity: insert.entity,
                component,
            });
        },
    );
    world.add_observer(
        move |remove: On<Remove<C>>, mut changes: ResMut<EntryChanges>| {
            changes.push(EntryChange {
                entity: remove.entity,
                component,
            });
        },
    );
    component
}
