use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_debug_value::DebugPath;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugUpdate;
use mcrs_minecraft_debug_value::DebugValue;
use mcrs_minecraft_engine_debug::SetDebugValue;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_navigation::SearchTraces;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::PathWalk;

use crate::path_value::countdown;
use crate::path_value::is_shown;
use crate::path_value::path_value;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownPath(Option<DebugPath>);

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PathChanged(Entity);

pub(crate) fn attach_paths(
    mobs: Populated<Entity, (With<PathWalk>, Without<ShownPath>)>,
    mut commands: Commands,
) {
    for mob in &mobs {
        commands.entity(mob).try_insert(ShownPath::default());
    }
}

pub(crate) fn show_paths(
    traces: Res<SearchTraces>,
    mut mobs: Query<(
        Entity,
        Option<&PathWalk>,
        &EntityType,
        &Attributes,
        &mut ShownPath,
    )>,
    mut values: MessageWriter<SetDebugValue>,
    mut changed: MessageWriter<PathChanged>,
) {
    changed.write_batch(traces.iter().map(|trace| PathChanged(trace.mob)));
    for (entity, walk, &kind, attributes, mut shown) in &mut mobs {
        let running = walk.and_then(|walk| Some((walk, walk.path()?)));
        match (running, &mut shown.0) {
            (None, None) => {}
            (None, held @ Some(_)) => {
                *held = None;
                values.write(clear(entity));
            }
            (Some((walk, path)), Some(held))
                if body_dimensions(kind, Some(attributes))
                    .is_some_and(|size| is_shown(&held.route, path, size.width)) =>
            {
                let countdown = countdown(walk);
                if held.countdown != countdown {
                    held.countdown = countdown;
                    values.write(SetDebugValue {
                        entity,
                        change: DebugChange::Countdown(countdown),
                    });
                }
            }
            (Some(_), _) => {
                changed.write(PathChanged(entity));
            }
        }
    }
}

pub(crate) fn send_paths(
    mut changed: MessageReader<PathChanged>,
    mut traces: ResMut<SearchTraces>,
    mut mobs: Query<(&PathWalk, &EntityType, &Attributes, &mut ShownPath)>,
    mut values: MessageWriter<SetDebugValue>,
) {
    for &PathChanged(entity) in changed.read() {
        let Ok((walk, &kind, attributes, mut shown)) = mobs.get_mut(entity) else {
            continue;
        };
        let Some(size) = body_dimensions(kind, Some(attributes)) else {
            continue;
        };
        let trace = traces.iter().find(|trace| trace.mob == entity);
        let value = path_value(walk, size.width, trace, shown.0.as_ref());
        if let Some(value) = value
            && shown.set_if_neq(ShownPath(Some(value.clone())))
        {
            values.write(SetDebugValue {
                entity,
                change: DebugChange::Update(DebugUpdate::Set(DebugValue::Path(value))),
            });
        }
    }
    traces.clear();
}

pub(crate) fn hide_paths(
    mobs: Populated<(Entity, &ShownPath)>,
    mut values: MessageWriter<SetDebugValue>,
    mut commands: Commands,
) {
    for (entity, shown) in &mobs {
        if shown.0.is_some() {
            values.write(clear(entity));
        }
        commands.entity(entity).try_remove::<ShownPath>();
    }
}

fn clear(entity: Entity) -> SetDebugValue {
    SetDebugValue {
        entity,
        change: DebugChange::Update(DebugUpdate::Clear(DebugType::EntityPaths)),
    }
}
