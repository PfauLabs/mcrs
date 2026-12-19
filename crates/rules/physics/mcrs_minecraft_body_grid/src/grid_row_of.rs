use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_query::PushTargets;
use mcrs_minecraft_collision_query::TeamSlot;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MotionRow;

#[must_use]
pub fn grid_row(
    key: EntityUuid,
    body: &BodyState,
    path: MovePath,
    motion: &MotionRow,
    scale: f64,
    id: EntityId,
    flags: GridFlags,
) -> GridRow {
    let dimensions = motion.dimensions.scaled(scale as f32);
    let position = body.position;
    let previous = if path.end == position {
        path.start
    } else {
        position
    };
    GridRow {
        position,
        previous,
        half_width: dimensions.width / 2.0,
        height: dimensions.height,
        key,
        id,
        root_vehicle: id,
        team: TeamSlot::default(),
        flags,
        push_targets: PushTargets::Each,
    }
}
