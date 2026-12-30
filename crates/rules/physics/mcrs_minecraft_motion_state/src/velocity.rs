use core::ops::{Deref, DerefMut};
use glam::DVec3;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Velocity(pub DVec3);

impl Deref for Velocity {
    type Target = DVec3;

    #[inline]
    fn deref(&self) -> &DVec3 {
        &self.0
    }
}

impl DerefMut for Velocity {
    #[inline]
    fn deref_mut(&mut self) -> &mut DVec3 {
        &mut self.0
    }
}
