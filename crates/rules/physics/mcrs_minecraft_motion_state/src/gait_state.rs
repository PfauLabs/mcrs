#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GaitState {
    pub jump_delay: u8,
    pub in_powder_snow: bool,
    pub stable_head_yaw: f32,
    pub stable_count: u8,
}
