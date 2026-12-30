#[must_use]
pub fn fluid_level_height(amount: u8) -> f32 {
    f32::from(amount) / 9.0
}

#[must_use]
pub fn fluid_surface_height(amount: u8, same_fluid_above: bool) -> f32 {
    if same_fluid_above {
        1.0
    } else {
        fluid_level_height(amount)
    }
}
