use crate::StateFlags;
use mcrs_minecraft_collision_shape::{BlockFlags, CollisionTable, PathType, Shape};
use mcrs_voxel::BlockStateId;

#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct PathState {
    pub kind: PathType,
    pub top: f64,
    pub flags: StateFlags,
}
impl PathState {
    pub(crate) const AIR: Self = Self {
        kind: PathType::Open,
        top: 0.0,
        flags: StateFlags::AIR,
    };
}
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Clone, Debug)]
pub struct PathTypeTable(Vec<PathState>);
impl PathTypeTable {
    #[must_use]
    pub fn new(collision: &CollisionTable) -> Self {
        let states = (0..collision.len())
            .map_while(|index| BlockStateId::checked(u16::try_from(index).ok()?, collision.len()))
            .map(|id| {
                let state = collision.state(id);
                let shape = collision.shape_without_context(state.class);
                let marks = [
                    (state.flags.contains(BlockFlags::AIR), StateFlags::AIR),
                    (shape.is_none(), StateFlags::LAND_PATHFINDABLE),
                    (
                        state.flags.contains(BlockFlags::WATER),
                        StateFlags::FLOATABLE_FLUID,
                    ),
                    (
                        state.flags.contains(BlockFlags::LEGACY_SOLID),
                        StateFlags::SOLID,
                    ),
                ];
                PathState {
                    kind: state.path,
                    top: shape.map_or(0.0, Shape::top),
                    flags: marks
                        .into_iter()
                        .filter(|(set, _)| *set)
                        .fold(StateFlags::default(), |flags, (_, flag)| flags.union(flag)),
                }
            })
            .collect();
        Self(states)
    }
    #[must_use]
    pub fn state(&self, id: BlockStateId) -> PathState {
        self.0.get(id.index()).copied().unwrap_or(PathState::AIR)
    }
}
