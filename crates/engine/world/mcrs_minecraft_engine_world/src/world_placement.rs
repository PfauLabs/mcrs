use bevy_ecs::prelude::Resource;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorldPlacement {
    Inline,
    Thread,
    #[default]
    Pool,
}
