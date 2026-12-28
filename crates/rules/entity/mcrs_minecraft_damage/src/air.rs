use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};

const REFILL_STEP: i16 = 4;
const DROWN_THRESHOLD: i16 = -20;
const OXYGEN_BONUS_DRAW: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
pub struct Air(i16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breath {
    Drain,
    Hold,
    Refill,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lungs {
    pub breathes_water: bool,
    pub holds_breath: bool,
    pub cannot_drown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum AirStep {
    Breathes,
    Drowns,
}

impl Lungs {
    #[must_use]
    pub const fn under_water(self) -> Breath {
        if self.breathes_water {
            Breath::Refill
        } else if self.holds_breath {
            Breath::Hold
        } else if self.cannot_drown {
            Breath::Refill
        } else {
            Breath::Drain
        }
    }
}

impl Default for Air {
    fn default() -> Self {
        Self::MAX
    }
}

impl Air {
    pub const MAX: Self = Self(300);

    #[must_use]
    pub const fn new(ticks: i16) -> Self {
        Self(ticks)
    }

    #[must_use]
    pub const fn ticks(self) -> i16 {
        self.0
    }

    pub fn breathe(
        &mut self,
        breath: Breath,
        oxygen_bonus: f64,
        key: &EntityUuid,
        tick: u64,
    ) -> AirStep {
        match breath {
            Breath::Hold => {}
            Breath::Refill => {
                if self.0 < Self::MAX.0 {
                    self.0 = self.0.saturating_add(REFILL_STEP).min(Self::MAX.0);
                }
            }
            Breath::Drain => {
                if !spared_by_bonus(oxygen_bonus, key, tick) {
                    self.0 = self.0.saturating_sub(1);
                }
                if self.0 <= DROWN_THRESHOLD {
                    self.0 = 0;
                    return AirStep::Drowns;
                }
            }
        }
        AirStep::Breathes
    }
}

fn spared_by_bonus(bonus: f64, key: &EntityUuid, tick: u64) -> bool {
    bonus > 0.0 && KeyedStream::new(key, tick).unit(OXYGEN_BONUS_DRAW) >= 1.0 / (bonus + 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oxygen_bonus_drains_with_the_inverse_probability() {
        let key = EntityUuid::from_u128(1);
        let drained = |oxygen_bonus: f64| {
            (0..10_000)
                .filter(|&tick| {
                    let mut air = Air::default();
                    let step = air.breathe(Breath::Drain, oxygen_bonus, &key, tick);
                    assert_eq!(step, AirStep::Breathes);
                    air != Air::default()
                })
                .count()
        };
        assert_eq!(drained(0.0), 10_000);
        let quarter = drained(3.0);
        assert!((2300..=2700).contains(&quarter), "drained={quarter}");
        let rare = drained(1024.0);
        assert!(rare < 50, "drained={rare}");
    }
}
