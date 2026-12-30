#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityScale(pub f64);

impl Default for EntityScale {
    fn default() -> Self {
        Self(1.0)
    }
}
