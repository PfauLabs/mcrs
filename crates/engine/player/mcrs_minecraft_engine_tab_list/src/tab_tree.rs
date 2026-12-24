use bevy_ecs::component::Component;
use bevy_ecs::entity::{Entity, EntityHashSet};
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::query::{Or, With};
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_text::Text;

use crate::tab_changes::TabNodeChanges;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable, on_insert = note_node, on_remove = note_node)]
pub struct TabList;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable, on_insert = note_node, on_remove = note_node)]
pub struct DefaultTabList;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable, on_insert = note_node, on_remove = note_node)]
pub struct TabColumn;

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable, on_insert = note_node, on_remove = note_node)]
pub struct TabText(pub Text);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable, on_insert = note_node, on_remove = note_node)]
pub enum TabPlayers {
    Everyone,
    Dimension,
    Viewers,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = ListViewers)]
pub struct ViewsList(pub Entity);

#[derive(Component, Debug, Default, PartialEq, Eq)]
#[relationship_target(relationship = ViewsList)]
pub struct ListViewers(EntityHashSet);

pub(crate) type IsTabNode = Or<(
    With<TabList>,
    With<TabColumn>,
    With<TabText>,
    With<TabPlayers>,
)>;

pub(crate) fn is_node(world: &DeferredWorld<'_>, entity: Entity) -> bool {
    world.get_entity(entity).is_ok_and(|entity| {
        entity.contains::<TabList>()
            || entity.contains::<TabColumn>()
            || entity.contains::<TabText>()
            || entity.contains::<TabPlayers>()
    })
}

pub(crate) fn note_node(mut world: DeferredWorld<'_>, context: HookContext) {
    if let Some(mut changes) = world.get_resource_mut::<TabNodeChanges>() {
        changes.note(context.entity);
    }
}
