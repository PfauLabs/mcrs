use mcrs_minecraft_wire::Hex;

const CHANNEL_MAX: f32 = 255.0;
const RGB_DIGITS: usize = 6;
const ARGB_DIGITS: usize = 8;

#[must_use]
pub const fn channel(byte: u32) -> f32 {
    (byte & 0xFF) as f32 / CHANNEL_MAX
}

#[must_use]
pub fn byte(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * CHANNEL_MAX) as u8
}

#[must_use]
pub const fn rgb(packed: u32) -> [f32; 3] {
    [channel(packed >> 16), channel(packed >> 8), channel(packed)]
}

#[must_use]
pub const fn argb(packed: u32) -> [f32; 4] {
    [
        channel(packed >> 16),
        channel(packed >> 8),
        channel(packed),
        channel(packed >> 24),
    ]
}

#[must_use]
pub fn pack_rgb([red, green, blue]: [f32; 3]) -> u32 {
    u32::from_be_bytes([0, byte(red), byte(green), byte(blue)])
}

#[must_use]
pub fn pack_argb([red, green, blue, alpha]: [f32; 4]) -> u32 {
    u32::from_be_bytes([byte(alpha), byte(red), byte(green), byte(blue)])
}

#[must_use]
pub fn hex_rgb(text: &str) -> Option<[f32; 3]> {
    packed(text, RGB_DIGITS).map(rgb)
}

#[must_use]
pub fn hex_argb(text: &str) -> Option<[f32; 4]> {
    packed(text, ARGB_DIGITS).map(argb)
}

fn packed(text: &str, digits: usize) -> Option<u32> {
    let hex = text.strip_prefix('#').filter(|hex| hex.len() == digits)?;
    Hex::parse_u32(hex)
}
