const TICKS: u64 = 60;
const FADE: u64 = 20;

#[must_use]
pub fn overlay_alpha(age: u64) -> Option<u8> {
    let alpha = TICKS.saturating_sub(age) * 255 / FADE;
    (alpha > 0).then(|| u8::try_from(alpha).unwrap_or(u8::MAX))
}
