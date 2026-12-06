use crate::sine_table::{ENTRIES_PER_RADIAN, current_entry, earlier_entry};

const QUARTER_TURN_ENTRIES: f64 = 16384.0;
const BETA_ENTRIES_PER_RADIAN: f32 = f32::from_bits(0x4622_f983);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sine {
    Nearest,
    Truncated,
    Beta,
}

impl Sine {
    #[inline]
    #[must_use]
    pub fn sin(self, radians: f64) -> f32 {
        match self {
            Sine::Nearest if radians >= 0.0 => current_entry(nearest_index(radians, 0.0)),
            Sine::Nearest => -current_entry(nearest_index(-radians, 0.0)),
            Sine::Truncated => earlier_entry((radians * ENTRIES_PER_RADIAN) as i64 as u16),
            Sine::Beta => earlier_entry((radians as f32 * BETA_ENTRIES_PER_RADIAN) as i32 as u16),
        }
    }

    #[inline]
    #[must_use]
    pub fn cos(self, radians: f64) -> f32 {
        match self {
            Sine::Nearest => {
                let magnitude = if radians >= 0.0 { radians } else { -radians };
                current_entry(nearest_index(magnitude, QUARTER_TURN_ENTRIES))
            }
            Sine::Truncated => {
                earlier_entry((radians * ENTRIES_PER_RADIAN + QUARTER_TURN_ENTRIES) as i64 as u16)
            }
            Sine::Beta => {
                earlier_entry((radians as f32 * BETA_ENTRIES_PER_RADIAN + 16384.0) as i32 as u16)
            }
        }
    }
}

#[inline]
fn nearest_index(radians: f64, offset: f64) -> u16 {
    (radians * ENTRIES_PER_RADIAN + offset + 0.5) as i64 as u16
}
