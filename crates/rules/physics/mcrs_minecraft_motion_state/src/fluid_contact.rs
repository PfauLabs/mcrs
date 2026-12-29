#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct FluidContact {
    pub water_height: f64,
    pub lava_height: f64,
    pub path_water: bool,
    pub path_lava: bool,
}

impl FluidContact {
    #[must_use]
    pub fn in_water(&self) -> bool {
        self.water_height > 0.0
    }

    #[must_use]
    pub fn in_lava(&self) -> bool {
        self.lava_height > 0.0
    }

    #[must_use]
    pub fn fall_multiplier(&self) -> f64 {
        if self.path_water || self.in_water() {
            0.0
        } else if self.in_lava() {
            0.5
        } else {
            1.0
        }
    }

    #[must_use]
    pub fn same_bits(&self, other: &Self) -> bool {
        self.water_height.to_bits() == other.water_height.to_bits()
            && self.lava_height.to_bits() == other.lava_height.to_bits()
            && self.path_water == other.path_water
            && self.path_lava == other.path_lava
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub enum LavaCurrent {
    #[default]
    Normal,
    Fast,
}

#[must_use]
pub fn fluid_jump_threshold(eye_height: f32) -> f64 {
    if f64::from(eye_height) < 0.4 {
        0.0
    } else {
        0.4
    }
}
