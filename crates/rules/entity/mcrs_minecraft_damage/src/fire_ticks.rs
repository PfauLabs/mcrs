use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};

const HIT_PERIOD: i16 = 20;
const FIRE_IGNITION: i16 = 160;
const LAVA_IGNITION: i16 = 300;
const PLAYER_GRACE: i16 = 20;
const FIRE_DRAW: u64 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct FireTicks(i16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flammability {
    pub is_player: bool,
    pub fire_immune: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FireContact {
    pub fire: bool,
    pub lava: bool,
    pub extinguisher: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum BurnStep {
    Unhurt,
    Burns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Extinguish {
    Nothing,
    Flames,
}

impl FireTicks {
    #[must_use]
    pub const fn new(ticks: i16) -> Self {
        Self(ticks)
    }

    #[must_use]
    pub const fn ticks(self) -> i16 {
        self.0
    }

    #[must_use]
    pub const fn is_burning(self) -> bool {
        self.0 > 0
    }

    pub fn burn(&mut self, flammability: Flammability, in_lava: bool) -> BurnStep {
        if !self.is_burning() {
            return BurnStep::Unhurt;
        }
        if flammability.fire_immune {
            self.0 = 0;
            return BurnStep::Unhurt;
        }
        let hits = self.0 % HIT_PERIOD == 0 && !in_lava;
        self.0 -= 1;
        if hits {
            BurnStep::Burns
        } else {
            BurnStep::Unhurt
        }
    }

    pub fn touch(
        &mut self,
        contact: FireContact,
        flammability: Flammability,
        key: &EntityUuid,
        tick: u64,
        in_rain: impl FnOnce() -> bool,
    ) -> Extinguish {
        let before = self.0;
        if !flammability.fire_immune {
            if contact.fire {
                self.catch_fire(flammability, key, tick);
            }
            if contact.lava {
                self.ignite(LAVA_IGNITION);
            }
        }
        let raised = self.0 > before;
        let extinguish = if contact.extinguisher && self.is_burning() {
            self.0 = 0;
            Extinguish::Flames
        } else {
            Extinguish::Nothing
        };
        if self.is_burning() && in_rain() {
            self.0 = 0;
        }
        if !self.is_burning() && !raised {
            self.0 = if flammability.is_player {
                -PLAYER_GRACE
            } else {
                0
            };
        }
        extinguish
    }

    fn catch_fire(&mut self, flammability: Flammability, key: &EntityUuid, tick: u64) {
        if self.0 < 0 {
            self.0 += 1;
        } else if flammability.is_player {
            let more = if KeyedStream::new(key, tick).unit(FIRE_DRAW) < 0.5 {
                1
            } else {
                2
            };
            self.0 = self.0.saturating_add(more);
        }
        if self.0 >= 0 {
            self.ignite(FIRE_IGNITION);
        }
    }

    fn ignite(&mut self, ticks: i16) {
        self.0 = self.0.max(ticks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    const MOB: Flammability = Flammability {
        is_player: false,
        fire_immune: false,
    };
    const PLAYER: Flammability = Flammability {
        is_player: true,
        fire_immune: false,
    };
    const IMMUNE: Flammability = Flammability {
        is_player: false,
        fire_immune: true,
    };
    const NOTHING: FireContact = FireContact {
        fire: false,
        lava: false,
        extinguisher: false,
    };
    const FIRE: FireContact = FireContact {
        fire: true,
        ..NOTHING
    };
    const LAVA: FireContact = FireContact {
        lava: true,
        ..NOTHING
    };
    const WATER: FireContact = FireContact {
        extinguisher: true,
        ..NOTHING
    };
    const FIRE_IN_WATER: FireContact = FireContact {
        fire: true,
        ..WATER
    };

    #[test]
    fn env_fir_004_to_007_one_contact_step_sets_the_fire_ticks() {
        let key = EntityUuid::from_u128(1);
        let flames = Extinguish::Flames;
        let nothing = Extinguish::Nothing;
        for (name, body, before, contact, extinguish, after) in [
            ("a mob ignites at once", MOB, 0, FIRE, nothing, 160..=160),
            ("fire keeps a long burn", MOB, 200, FIRE, nothing, 200..=200),
            ("a player warms up", PLAYER, -20, FIRE, nothing, -19..=-19),
            ("a player ignites", PLAYER, -1, FIRE, nothing, 160..=160),
            ("a player heats", PLAYER, 200, FIRE, nothing, 201..=202),
            ("lava has no grace", PLAYER, -20, LAVA, nothing, 300..=300),
            ("lava on a mob", MOB, 0, LAVA, nothing, 300..=300),
            ("immune in fire", IMMUNE, 0, FIRE, nothing, 0..=0),
            ("immune in lava", IMMUNE, 0, LAVA, nothing, 0..=0),
            ("water on a mob", MOB, 100, WATER, flames, 0..=0),
            ("water on a player", PLAYER, 100, WATER, flames, -20..=-20),
            (
                "water keeps the grace",
                PLAYER,
                -20,
                WATER,
                nothing,
                -20..=-20,
            ),
            ("fire in water", MOB, 0, FIRE_IN_WATER, flames, 0..=0),
            ("a broken stay", PLAYER, -5, NOTHING, nothing, -20..=-20),
            ("a new player", PLAYER, 0, NOTHING, nothing, -20..=-20),
            ("a burning player", PLAYER, 5, NOTHING, nothing, 5..=5),
        ] {
            let mut ticks = FireTicks::new(before);
            let dry = || false;
            assert_eq!(
                ticks.touch(contact, body, &key, 7, dry),
                extinguish,
                "{name}"
            );
            assert!(after.contains(&ticks.ticks()), "{name}: {ticks:?}");
        }
    }

    #[test]
    fn env_fir_007_rain_clears_a_burning_body_after_its_blocks_and_only_that() {
        let key = EntityUuid::from_u128(1);
        for (name, body, before, contact, asks, after) in [
            ("a burning mob", MOB, 100, NOTHING, true, 0),
            ("a burning player", PLAYER, 100, NOTHING, true, -20),
            ("a mob in fire", MOB, 0, FIRE, true, 0),
            ("a player ignites", PLAYER, -1, FIRE, true, 0),
            ("a player warms up", PLAYER, -20, FIRE, false, -19),
            ("a mob at rest", MOB, 0, NOTHING, false, 0),
            ("water comes first", MOB, 100, WATER, false, 0),
        ] {
            let mut ticks = FireTicks::new(before);
            let mut asked = false;
            let _ = ticks.touch(contact, body, &key, 7, || {
                asked = true;
                true
            });
            assert_eq!((ticks.ticks(), asked), (after, asks), "{name}");
        }
    }

    #[test]
    fn env_fir_002_a_burn_hits_each_twenty_ticks_outside_lava() {
        let hits = |ignited: i16, body, in_lava| {
            let mut ticks = FireTicks::new(ignited);
            let mut hits = Vec::new();
            for tick in 1..=ignited {
                if ticks.burn(body, in_lava) == BurnStep::Burns {
                    hits.push(tick);
                }
            }
            assert_eq!(ticks, FireTicks::default());
            hits
        };
        let schedule = vec![1, 21, 41, 61, 81, 101, 121, 141];
        assert_eq!(hits(160, MOB, false), schedule);
        assert_eq!(hits(160, PLAYER, false), schedule);
        assert_eq!(hits(160, MOB, true), []);
        assert_eq!(hits(160, IMMUNE, false), []);
    }
}
