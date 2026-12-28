use bevy_ecs::component::{Component, ComponentId};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use mcrs_minecraft_entity_kind::kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntryChange {
    pub entity: Entity,
    pub component: ComponentId,
}

#[derive(Debug, Default)]
struct ChangeQueue(Vec<EntryChange>);

impl ChangeQueue {
    fn take_by_entity(&mut self, mut take: impl FnMut(Entity, &[EntryChange])) {
        self.0.sort_unstable();
        self.0.dedup();
        for changes in self.0.chunk_by(|left, right| left.entity == right.entity) {
            if let Some(first) = changes.first() {
                take(first.entity, changes);
            }
        }
        self.0.clear();
    }
}

#[derive(Resource, Debug, Default)]
pub struct EntryChanges {
    queue: ChangeQueue,
    observed: Vec<ComponentId>,
}

impl EntryChanges {
    pub fn take_by_entity(&mut self, take: impl FnMut(Entity, &[EntryChange])) {
        self.queue.take_by_entity(take);
    }
}

#[derive(Resource, Debug, Default)]
pub struct PlayerEntryChanges(ChangeQueue);

impl PlayerEntryChanges {
    pub fn take_by_entity(&mut self, take: impl FnMut(Entity, &[EntryChange])) {
        self.0.take_by_entity(take);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
#[must_use]
pub fn entries_changed(changes: Res<EntryChanges>) -> bool {
    !changes.queue.0.is_empty()
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
#[must_use]
pub fn player_entries_changed(changes: Res<PlayerEntryChanges>) -> bool {
    !changes.0.0.is_empty()
}

#[derive(SystemParam)]
struct ChangeQueues<'w, 's> {
    players: Query<'w, 's, (), With<kind::Player>>,
    of_players: ResMut<'w, PlayerEntryChanges>,
    of_others: ResMut<'w, EntryChanges>,
}

impl ChangeQueues<'_, '_> {
    fn push(&mut self, change: EntryChange) {
        let queue = if self.players.contains(change.entity) {
            &mut self.of_players.0
        } else {
            &mut self.of_others.queue
        };
        queue.0.push(change);
    }
}

pub(crate) fn queue_changes<C: Component>(world: &mut World) -> ComponentId {
    let component = world.register_component::<C>();
    let mut changes = world.get_resource_or_init::<EntryChanges>();
    if changes.observed.contains(&component) {
        return component;
    }
    changes.observed.push(component);
    world.add_observer(move |insert: On<Insert<C>>, mut queues: ChangeQueues| {
        queues.push(EntryChange {
            entity: insert.entity,
            component,
        });
    });
    world.add_observer(move |remove: On<Remove<C>>, mut queues: ChangeQueues| {
        queues.push(EntryChange {
            entity: remove.entity,
            component,
        });
    });
    component
}
