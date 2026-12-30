const CLIENT_DEFAULT_HEALTH: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
pub struct ShownHealth(pub f32);

impl Default for ShownHealth {
    fn default() -> Self {
        Self(CLIENT_DEFAULT_HEALTH)
    }
}

impl ShownHealth {
    #[must_use]
    pub fn is_dying(self) -> bool {
        self.0 <= 0.0
    }
}
