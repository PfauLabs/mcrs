pub const DEFAULT_MAX_AIR: i16 = 300;
pub const DROWNING_THRESHOLD: i16 = -20;
pub const DROWNING_DAMAGE: f32 = 2.0;
pub const AIR_REFILL_PER_TICK: i16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct AirSupply {
    pub current: i16,
    pub max: i16,
}

impl Default for AirSupply {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_AIR)
    }
}

impl AirSupply {
    #[must_use]
    pub const fn new(max: i16) -> Self {
        Self { current: max, max }
    }

    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.current >= self.max
    }
}

pub fn tick_air_supply(
    air: &mut AirSupply,
    eyes_in_water: bool,
    respiration_level: u8,
    water_breathing: bool,
    invulnerable: bool,
    rng_roll: u8,
) -> bool {
    if !eyes_in_water || water_breathing || invulnerable {
        if air.current < air.max {
            air.current = air.current.saturating_add(AIR_REFILL_PER_TICK).min(air.max);
        }
        return false;
    }
    let divisor = u16::from(respiration_level).saturating_add(1);
    let skip_decrement = respiration_level > 0 && (u16::from(rng_roll) % divisor) > 0;
    if !skip_decrement {
        air.current = air.current.saturating_sub(1);
    }
    if air.current <= DROWNING_THRESHOLD {
        air.current = 0;
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_supply_depletes_underwater_deals_drowning_and_refills_in_air() {
        let mut air = AirSupply::default();
        assert_eq!(air.current, DEFAULT_MAX_AIR);
        assert_eq!(air.max, 300);

        for tick in 1..=319 {
            let damaged = tick_air_supply(&mut air, true, 0, false, false, 0);
            assert!(!damaged, "tick {tick} must not deal drowning damage");
            assert_eq!(air.current, 300 - tick);
        }

        let drowned = tick_air_supply(&mut air, true, 0, false, false, 0);
        assert!(drowned, "tick 320 must deal drowning damage");
        assert_eq!(air.current, 0, "air resets to 0 after drowning hit");
        assert_eq!(DROWNING_DAMAGE, 2.0);

        for tick in 1..=19 {
            assert!(!tick_air_supply(&mut air, true, 0, false, false, 0));
            assert_eq!(air.current, -tick);
        }
        assert!(tick_air_supply(&mut air, true, 0, false, false, 0));
        assert_eq!(air.current, 0);

        for step in 1..=75 {
            assert!(!tick_air_supply(&mut air, false, 0, false, false, 0));
            assert_eq!(air.current, (step * 4).min(300));
        }
        assert_eq!(air.current, 300);
        assert!(!tick_air_supply(&mut air, false, 0, false, false, 0));
        assert_eq!(air.current, 300);

        let mut resp = AirSupply::default();
        let mut decrements = 0;
        for roll in 0..8_u8 {
            let before = resp.current;
            assert!(!tick_air_supply(&mut resp, true, 3, false, false, roll));
            if resp.current < before {
                decrements += 1;
            }
        }
        assert_eq!(decrements, 2, "respiration 3 skips 3 of 4 rolls");

        let mut protected = AirSupply {
            current: 100,
            max: 300,
        };
        assert!(!tick_air_supply(&mut protected, true, 0, true, false, 0));
        assert_eq!(protected.current, 104, "water breathing refills underwater");

        let mut creative = AirSupply {
            current: 100,
            max: 300,
        };
        assert!(!tick_air_supply(&mut creative, true, 0, false, true, 0));
        assert_eq!(creative.current, 104, "invulnerable refills underwater");
    }
}
