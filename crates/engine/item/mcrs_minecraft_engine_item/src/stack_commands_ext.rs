use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use bevy_math::DVec3;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::Patch;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::CurrentRegistries;
use tracing::warn;

use crate::Dropped;
use crate::give::put_in;
use crate::placement::Placement;
use crate::placement::put_at;
use crate::placement::swap;
use mcrs_minecraft_engine_slots::touch;

pub trait StackCommandsExt {
    fn set<T: TypedWrite<'static> + Send + 'static>(&mut self, value: T) -> &mut Self;

    fn unset<T: Typed<'static>>(&mut self) -> &mut Self;

    fn reset<T: Typed<'static>>(&mut self) -> &mut Self;

    fn consume(&mut self, count: u8) -> &mut Self;

    fn put_in(&mut self, holder: Entity) -> &mut Self;

    fn put_at(&mut self, holder: Entity, index: u16) -> &mut Self;

    fn swap_with(&mut self, other: Entity) -> &mut Self;

    fn drop_at(&mut self, pos: DVec3) -> &mut Self;

    fn touch(&mut self) -> &mut Self;
}

impl StackCommandsExt for EntityCommands<'_> {
    fn set<T: TypedWrite<'static> + Send + 'static>(&mut self, value: T) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            store(entity, |patch, table, registries, prototype| {
                match table.zip(registries) {
                    Some((table, registries)) => patch.set_typed(
                        &value,
                        &RegistryNames::new(&registries, &table),
                        prototype,
                    ),
                    None => patch.set_typed(&value, &NoNames, prototype),
                }
                .unwrap_or_else(|error| {
                    warn!(%error, "a stack component did not apply");
                    false
                })
            });
        })
    }

    fn unset<T: Typed<'static>>(&mut self) -> &mut Self {
        self.queue_silenced(|entity: EntityWorldMut| {
            store(entity, |patch, _, _, prototype| {
                if prototype
                    .and_then(|prototype| prototype.opaque_value(T::TYPE))
                    .is_some()
                {
                    patch.put_entry(PatchEntry::Removal(T::TYPE))
                } else {
                    patch.remove_type(T::TYPE)
                }
            });
        })
    }

    fn reset<T: Typed<'static>>(&mut self) -> &mut Self {
        self.queue_silenced(|entity: EntityWorldMut| {
            store(entity, |patch, _, _, _| patch.remove_type(T::TYPE));
        })
    }

    fn consume(&mut self, count: u8) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| consume(entity, count))
    }

    fn put_in(&mut self, holder: Entity) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let stack = entity.id();
            put_in(entity.into_world_mut(), holder, stack);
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

fn store(
    mut entity: EntityWorldMut,
    write: impl FnOnce(
        &mut Patch,
        Option<ItemTable>,
        Option<CurrentRegistries>,
        Option<&Prototype>,
    ) -> bool,
) {
    let Some(&kind) = entity.get::<Kind>() else {
        return;
    };
    let table = entity.world().get_resource::<ItemTable>().copied();
    let prototype = table.and_then(|table| table.prototypes().prototype(kind));
    let registries = entity.world().get_resource::<CurrentRegistries>().cloned();
    let Some(mut patch) = entity.get_mut::<Patch>() else {
        return;
    };
    if write(patch.bypass_change_detection(), table, registries, prototype) {
        patch.set_changed();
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
