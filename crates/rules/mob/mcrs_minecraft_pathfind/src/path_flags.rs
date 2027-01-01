bitflags::bitflags! {
    #[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PathFlags: u8 {
        const CLOSED_DOORS = 1;
        const PASS_DOORS = 2;
        const WATER_SURFACE = 4;
        const WALK_OVER_FENCES = 8;
    }
}

impl Default for PathFlags {
    fn default() -> Self {
        Self::PASS_DOORS
    }
}
