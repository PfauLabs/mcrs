use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::DeferredWorld;
use smallvec::SmallVec;

use crate::MenuParts;

#[derive(Resource, Debug, Default)]
pub struct HolderMenus(EntityHashMap<SmallVec<[Entity; 1]>>);

impl HolderMenus {
    #[must_use]
    pub fn menus_of(&self, holder: Entity) -> &[Entity] {
        self.0.get(&holder).map_or(&[], SmallVec::as_slice)
    }
}

pub(crate) fn index_parts(mut world: DeferredWorld, context: HookContext) {
    let menu = context.entity;
    let Some(parts) = world.get::<MenuParts>(menu).copied() else {
        return;
    };
    let Some(mut index) = world.get_resource_mut::<HolderMenus>() else {
        return;
    };
    for &holder in parts.holders() {
        let menus = index.0.entry(holder).or_default();
        if !menus.contains(&menu) {
            menus.push(menu);
        }
    }
}

pub(crate) fn unindex_parts(mut world: DeferredWorld, context: HookContext) {
    let menu = context.entity;
    let Some(parts) = world.get::<MenuParts>(menu).copied() else {
        return;
    };
    let Some(mut index) = world.get_resource_mut::<HolderMenus>() else {
        return;
    };
    for &holder in parts.holders() {
        let Some(menus) = index.0.get_mut(&holder) else {
            continue;
        };
        menus.retain(|other| *other != menu);
        if menus.is_empty() {
            index.0.remove(&holder);
        }
    }
}
