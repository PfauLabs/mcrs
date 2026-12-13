use std::sync::LazyLock;

pub const SINE_TABLE_LEN: usize = 65536;

pub(crate) const ENTRIES_PER_RADIAN: f64 = 10430.378350470453;

const QUARTER_TURN: usize = 16384;
const HALF_TURN: usize = 32768;
const THREE_QUARTER_TURN: usize = 49152;

static EARLIER: LazyLock<Box<[f32; SINE_TABLE_LEN]>> = LazyLock::new(|| {
    let mut entries = Box::new([0.0; SINE_TABLE_LEN]);
    for (index, entry) in entries.iter_mut().enumerate() {
        *entry = (index as f64 / ENTRIES_PER_RADIAN).sin() as f32;
    }
    entries
});

static CURRENT: LazyLock<Box<[f32; SINE_TABLE_LEN]>> = LazyLock::new(|| {
    let mut entries = Box::new([0.0; SINE_TABLE_LEN]);
    for (index, (entry, &earlier)) in entries.iter_mut().zip(EARLIER.iter()).enumerate() {
        *entry = match index {
            0 | HALF_TURN => 0.0,
            QUARTER_TURN => 1.0,
            THREE_QUARTER_TURN => -1.0,
            _ => earlier,
        };
    }
    entries
});

#[must_use]
pub fn sine_table() -> &'static [f32; SINE_TABLE_LEN] {
    &CURRENT
}

#[inline]
pub(crate) fn current_entry(index: u16) -> f32 {
    CURRENT.get(usize::from(index)).copied().unwrap_or(0.0)
}

pub(crate) fn earlier_entry(index: u16) -> f32 {
    EARLIER.get(usize::from(index)).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_earlier_table_differs_from_the_current_one_only_at_the_half_turn() {
        let differences: Vec<usize> = (0..SINE_TABLE_LEN)
            .filter(|&index| CURRENT[index].to_bits() != EARLIER[index].to_bits())
            .collect();
        assert_eq!(differences, [HALF_TURN]);
        assert_eq!(EARLIER[HALF_TURN].to_bits(), 0x250d_3132);
    }
}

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
