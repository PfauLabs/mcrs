use bevy_math::DVec3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayerView {
    pub(crate) position: DVec3,
    pub(crate) on_ground: bool,
}
