use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_debug_value::PathCountdown;
use mcrs_minecraft_debug_value::PathRoute;
use mcrs_minecraft_engine_entity_motion::entity_dimensions;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_navigation::SearchTraces;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::PathWalk;

use crate::path_value::clear_route;
use crate::path_value::countdown;
use crate::path_value::is_shown;
use crate::path_value::write_path;
use crate::path_value::write_search;

pub(crate) fn attach_paths(
    mobs: Populated<Entity, (With<PathWalk>, Without<PathRoute>)>,
    mut commands: Commands,
) {
    for mob in &mobs {
        commands.entity(mob).try_insert(PathRoute::default());
    }
}

pub(crate) fn show_paths(
    mut traces: ResMut<SearchTraces>,
    mut mobs: Query<(
        &PathWalk,
        &EntityType,
        Option<&Attributes>,
        &mut PathRoute,
        &mut PathCountdown,
    )>,
) {
    for trace in traces.iter() {
        if let Ok((walk, _, _, mut route, _)) = mobs.get_mut(trace.mob)
            && walk.path().is_some()
        {
            write_search(&mut route, trace);
        }
    }
    traces.clear();
    for (walk, &kind, attributes, mut route, mut shown) in &mut mobs {
        let Some(path) = walk.path() else {
            if !route.nodes.is_empty() {
                clear_route(&mut route);
            }
            continue;
        };
        let Some(size) = entity_dimensions(kind, attributes) else {
            continue;
        };
        if !is_shown(&route, path, size.width) {
            write_path(&mut route, path, size.width);
        }
        shown.set_if_neq(countdown(walk));
    }
}

pub(crate) fn hide_paths(
    mobs: Query<Entity, (With<PathWalk>, With<PathRoute>)>,
    mut commands: Commands,
) {
    for mob in &mobs {
        commands
            .entity(mob)
            .try_remove::<(PathRoute, PathCountdown)>();
    }
}

pub(crate) fn release_path(removed: On<Remove<PathWalk>>, mut commands: Commands) {
    commands
        .entity(removed.entity)
        .try_remove::<(PathRoute, PathCountdown)>();
}
