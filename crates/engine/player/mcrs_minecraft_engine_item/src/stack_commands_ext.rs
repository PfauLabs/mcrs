use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use bevy_math::DVec3;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_table::ItemTable;

use crate::Dropped;
use crate::Removed;
use crate::give::Overflow;
use crate::give::put_in;
use crate::in_slot::touch;
use crate::placement::Placement;
use crate::placement::put_at;
use crate::placement::swap;

pub trait StackCommandsExt {
    fn set<T: ItemComponent + Component>(&mut self, value: T) -> &mut Self;

    fn unset<T: ItemComponent + Component>(&mut self) -> &mut Self;

    fn reset<T: ItemComponent + Component>(&mut self) -> &mut Self;

    fn consume(&mut self, count: u8) -> &mut Self;

    fn put_in(&mut self, holder: Entity) -> &mut Self;

    fn put_at(&mut self, holder: Entity, index: u16) -> &mut Self;

    fn swap_with(&mut self, other: Entity) -> &mut Self;

    fn drop_at(&mut self, pos: DVec3) -> &mut Self;

    fn touch(&mut self) -> &mut Self;
}

impl StackCommandsExt for EntityCommands<'_> {
    fn set<T: ItemComponent + Component>(&mut self, value: T) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| store(entity, Target::Value(value)))
    }

    fn unset<T: ItemComponent + Component>(&mut self) -> &mut Self {
        self.queue_silenced(|entity: EntityWorldMut| store::<T>(entity, Target::Removed))
    }

    fn reset<T: ItemComponent + Component>(&mut self) -> &mut Self {
        self.queue_silenced(|entity: EntityWorldMut| store::<T>(entity, Target::Prototype))
    }

    fn consume(&mut self, count: u8) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| consume(entity, count))
    }

    fn put_in(&mut self, holder: Entity) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let stack = entity.id();
            put_in(entity.into_world_mut(), holder, stack, Overflow::Keep);
        })
    }

    fn put_at(&mut self, holder: Entity, index: u16) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let stack = entity.id();
            put_at(entity.into_world_mut(), stack, holder, index);
        })
    }

    fn swap_with(&mut self, other: Entity) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let stack = entity.id();
            swap(entity.into_world_mut(), stack, other);
        })
    }

    fn drop_at(&mut self, pos: DVec3) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let stack = entity.id();
            Placement::World(Dropped { pos }).apply_raw(entity.into_world_mut(), stack);
        })
    }

    fn touch(&mut self) -> &mut Self {
        self.queue_silenced(|mut entity: EntityWorldMut| touch(&mut entity))
    }
}

enum Target<T> {
    Value(T),
    Removed,
    Prototype,
}

fn store<T: ItemComponent + Component>(mut entity: EntityWorldMut, target: Target<T>) {
    let Some(&kind) = entity.get::<Kind>() else {
        return;
    };
    let prototype = (entity.world().get_resource::<ItemTable>())
        .and_then(|table| table.prototypes().prototype(kind));
    let base = prototype.and_then(Prototype::get::<T>);
    let removal = matches!(target, Target::Removed) && base.is_some();
    let value = match target {
        Target::Value(value) => Some(value),
        Target::Removed => None,
        Target::Prototype => base.map(T::borrow_static),
    };
    let mut changed = false;
    match value {
        Some(value) if Some(&value) != T::neutral() => {
            if entity.get::<T>() != Some(&value) {
                entity.insert(value);
                changed = true;
            }
        }
        Some(_) | None => {
            if entity.contains::<T>() {
                entity.remove::<T>();
                changed = true;
            }
        }
    }
    if let Some(key) = T::builtin_key().filter(|_| T::neutral().is_some()) {
        let removed = entity.get::<Removed>().copied();
        let current = removed.unwrap_or(Removed::EMPTY);
        let next = if removal {
            current.with(key)
        } else {
            current.without(key)
        };
        if next.rows().is_empty() {
            if removed.is_some() {
                entity.remove::<Removed>();
                changed = true;
            }
        } else if next != current {
            entity.insert(next);
            changed = true;
        }
    }
    if changed {
        touch(&mut entity);
    }
}

fn consume(mut entity: EntityWorldMut, items: u8) {
    if !entity.contains::<Kind>() {
        return;
    }
    let Some(&count) = entity.get::<Count>() else {
        return;
    };
    match count.get().checked_sub(items).and_then(Count::new) {
        Some(left) if left == count => {}
        Some(left) => {
            entity.insert(left);
            touch(&mut entity);
        }
        None => entity.despawn(),
    }
}
