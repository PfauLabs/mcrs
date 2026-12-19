#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GaitState {
    pub jump_delay: u8,
    pub in_powder_snow: bool,
}
