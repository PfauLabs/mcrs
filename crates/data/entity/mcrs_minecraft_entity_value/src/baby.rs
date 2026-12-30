#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Baby(pub bool);
