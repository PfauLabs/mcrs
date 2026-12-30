use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_text::Text;

use crate::tab_changes::TabPlayerChanges;
use crate::tab_tree::{is_node, note_node};

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabName(pub Text);

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabPrefix(pub Text);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabOrder(pub i32);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabPing(pub i32);

#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabSkin(pub ProfileProperties);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabGameMode(pub GameMode);

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabHeader(pub Text);

#[derive(Component, Clone, Debug, PartialEq)]
#[component(immutable, storage = "SparseSet", on_insert = note, on_remove = note)]
pub struct TabFooter(pub Text);

fn note(mut world: DeferredWorld<'_>, context: HookContext) {
    if let Some(mut changes) = world.get_resource_mut::<TabPlayerChanges>() {
        changes.note(context.entity);
    }
    if is_node(&world, context.entity) {
        note_node(world, context);
    }
}
