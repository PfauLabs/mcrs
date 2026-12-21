#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GaitState {
    pub jump_delay: u8,
    pub in_powder_snow: bool,
    pub stable_head_yaw: f32,
    pub stable_count: u8,
}

impl GaitState {
    #[must_use]
    pub fn same_bits(&self, other: &Self) -> bool {
        self.jump_delay == other.jump_delay
            && self.in_powder_snow == other.in_powder_snow
            && self.stable_head_yaw.to_bits() == other.stable_head_yaw.to_bits()
            && self.stable_count == other.stable_count
    }
}
