use bevy_ecs::prelude::SystemSet;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionMembershipSet {
    AfterPlayerMoves,
    AfterPass,
    AfterStages,
}
