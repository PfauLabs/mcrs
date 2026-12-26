use mcrs_minecraft_collision_shape::PathType;
use mcrs_voxel::BlockPos;

pub fn block_path_type(
    at: BlockPos,
    lowest_y: i32,
    mut state_type_at: impl FnMut(BlockPos) -> PathType,
) -> PathType {
    path_type_over_floor(at, lowest_y, &mut state_type_at)
        .unwrap_or_else(|| path_type_among_neighbours(at, state_type_at))
}

pub(crate) fn path_type_over_floor(
    at: BlockPos,
    lowest_y: i32,
    mut state_type_at: impl FnMut(BlockPos) -> PathType,
) -> Option<PathType> {
    let kind = state_type_at(at);
    if kind != PathType::Open || at.y <= lowest_y {
        return Some(kind);
    }
    PathType::over(state_type_at(at.below()))
}

pub(crate) fn path_type_among_neighbours(
    at: BlockPos,
    mut state_type_at: impl FnMut(BlockPos) -> PathType,
) -> PathType {
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if (dx != 0 || dz != 0)
                    && let Some(kind) = state_type_at(at.offset(dx, dy, dz)).as_neighbour()
                {
                    return kind;
                }
            }
        }
    }
    PathType::Walkable
}
