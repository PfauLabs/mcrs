use mcrs_minecraft_entity_key::EntityId;

use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_query::PushTargets;
use mcrs_minecraft_collision_query::TeamSlot;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_motion_state::MotionRow;

#[must_use]
pub fn grid_row(
    state: &EntityState,
    motion: &MotionRow,
    scale: f64,
    id: EntityId,
    flags: GridFlags,
) -> Option<GridRow> {
    if !state.is_living() {
        return None;
    }
    let dimensions = motion.dimensions.scaled(scale as f32);
    let position = state.body.position;
    let previous = if state.last_path.end == position {
        state.last_path.start
    } else {
        position
    };
    Some(GridRow {
        position,
        previous,
        half_width: dimensions.width / 2.0,
        height: dimensions.height,
        key: state.key,
        id,
        root_vehicle: id,
        team: TeamSlot::default(),
        flags,
        push_targets: PushTargets::Each,
    })
}
