#[cfg(feature = "bevy")]
use bevy_ecs::query::{AnyOf, Changed, Or};
use mcrs_minecraft_motion_state::Transform;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawnAt(pub Transform);

#[cfg(feature = "bevy")]
pub type DrawnAtQuery = AnyOf<(&'static Transform, &'static DrawnAt)>;

pub type DrawnAtRow<'a> = (Option<&'a Transform>, Option<&'a DrawnAt>);

#[cfg(feature = "bevy")]
pub type DrawnAtChanged = Or<(Changed<Transform>, Changed<DrawnAt>)>;

impl From<DrawnAtRow<'_>> for DrawnAt {
    fn from((transform, drawn_at): DrawnAtRow<'_>) -> Self {
        transform
            .map(|&transform| Self(transform))
            .or(drawn_at.copied())
            .unwrap_or_default()
    }
}
