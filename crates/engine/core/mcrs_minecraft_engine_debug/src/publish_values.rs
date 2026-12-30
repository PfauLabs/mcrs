use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::lifecycle::RemovedComponents;
use bevy_ecs::query::Changed;
use bevy_ecs::query::Or;
use bevy_ecs::query::Without;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::Ref;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_debug_value::DebugGoals;
use mcrs_minecraft_debug_value::DebugPath;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugUpdate;
use mcrs_minecraft_debug_value::DebugValue;
use mcrs_minecraft_debug_value::PathCountdown;
use mcrs_minecraft_debug_value::PathRoute;
use mcrs_minecraft_engine_entity_motion_replication::PublishedTile;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_replication::MobReport;

pub(crate) fn publish_paths(
    paths: Query<
        (
            &MotionId,
            Ref<PublishedTile>,
            Ref<PathRoute>,
            &PathCountdown,
        ),
        Or<(
            Changed<PathRoute>,
            Changed<PathCountdown>,
            Changed<PublishedTile>,
        )>,
    >,
    mut events: ResMut<TileEvents>,
) {
    for (&id, published, route, &countdown) in &paths {
        let Some(tile) = published.tile() else {
            continue;
        };
        let change = if !route.is_changed() && !published.is_changed() {
            DebugChange::Countdown(countdown)
        } else if route.nodes.is_empty() {
            DebugChange::Update(DebugUpdate::Clear(DebugType::EntityPaths))
        } else {
            DebugChange::Update(DebugUpdate::Set(DebugValue::Path(DebugPath {
                route: PathRoute::clone(&route),
                countdown,
            })))
        };
        push(&mut events, tile, id, change);
    }
}

pub(crate) fn publish_goals(
    mobs: Query<
        (&MotionId, &PublishedTile, &DebugGoals),
        Or<(Changed<DebugGoals>, Changed<PublishedTile>)>,
    >,
    mut events: ResMut<TileEvents>,
) {
    for (&id, published, goals) in &mobs {
        let Some(tile) = published.tile() else {
            continue;
        };
        let update = if goals.0.is_empty() {
            DebugUpdate::Clear(DebugType::GoalSelectors)
        } else {
            DebugUpdate::Set(DebugValue::Goals(goals.clone()))
        };
        push(&mut events, tile, id, DebugChange::Update(update));
    }
}

pub(crate) fn clear_removed_values(
    mut paths: RemovedComponents<PathRoute>,
    mut goals: RemovedComponents<DebugGoals>,
    pathless: Query<(&MotionId, &PublishedTile), Without<PathRoute>>,
    goalless: Query<(&MotionId, &PublishedTile), Without<DebugGoals>>,
    mut events: ResMut<TileEvents>,
) {
    let removed = pathless
        .iter_many(paths.read())
        .map(|entity| (entity, DebugType::EntityPaths))
        .chain(
            goalless
                .iter_many(goals.read())
                .map(|entity| (entity, DebugType::GoalSelectors)),
        );
    for (published, kind) in removed {
        if let Ok((&id, published)) = published
            && let Some(tile) = published.tile()
        {
            let change = DebugChange::Update(DebugUpdate::Clear(kind));
            push(&mut events, tile, id, change);
        }
    }
}

fn push(events: &mut TileEvents, tile: TileKey, MotionId(id): MotionId, change: DebugChange) {
    events.push(tile, id, EntityEvent::Data(MobReport::Debug(change).into()));
}
