use mcrs_minecraft_numeric::floor_i32;

pub const END_FOG_FACTOR_773: f32 = 0.15;

const CHANNEL_MAX: u32 = 255;
const SHIFTS: [u32; 3] = [16, 8, 0];

#[must_use]
pub fn end_fog_773(packed: u32) -> u32 {
    SHIFTS.iter().fold(0, |out, shift| {
        let channel = (packed >> shift) & CHANNEL_MAX;
        let divided = (channel as f32 / END_FOG_FACTOR_773 + 0.5) as u32;
        out | (divided.min(CHANNEL_MAX) << shift)
    })
}

#[must_use]
pub fn cloud_height_773(height: f32) -> i32 {
    floor_i32(height)
}
