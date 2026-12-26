use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_query::TeamSlot;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::Pushable;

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
        push_targets: motion.push_targets,
    }
}

#[must_use]
pub fn pushable_flags(pushable: Pushable, liveness: Liveness, gait: &GaitState) -> GridFlags {
    let holds = match pushable {
        Pushable::Living => liveness == Liveness::Alive && !gait.climbing,
        Pushable::Always => true,
        Pushable::Never => false,
    };
    if holds {
        GridFlags::PUSHABLE
    } else {
        GridFlags::empty()
    }
}
