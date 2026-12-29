use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};

const HIT_PERIOD: i16 = 20;
const FIRE_IGNITION: i16 = 160;
const LAVA_IGNITION: i16 = 300;
const PLAYER_GRACE: i16 = 20;
const FIRE_DRAW: u64 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct FireTicks(i16);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flammability {
    pub is_player: bool,
    pub fire_immune: bool,
    pub invulnerable: bool,
    pub burning_time: f64,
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
        self.write(flammability, self.0 - 1);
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
        ignition: impl FnOnce(i16) -> Option<i16>,
    ) {
        let before = self.0;
        let mut ignited = None;
        if !flammability.fire_immune {
            if contact.fire {
                self.warm_up(flammability, key, tick);
                if self.0 >= 0 {
                    ignited = Some(FIRE_IGNITION);
                }
            }
            if contact.lava {
                ignited = Some(LAVA_IGNITION);
            }
        }
        if let Some(ticks) = ignited {
            let ticks = libm::ceil(f64::from(ticks) * flammability.burning_time) as i16;
            if self.0 < ticks {
                match ignition(ticks) {
                    Some(ticks) => self.ignite(flammability, ticks),
                    None => self.0 = before,
                }
            }
        }
        let raised = self.0 > before;
        if contact.extinguisher && self.is_burning() {
            self.0 = 0;
        }
        if !self.is_burning() && !raised {
            self.0 = if flammability.is_player {
                -PLAYER_GRACE
            } else {
                0
            };
        }
    }

    fn warm_up(&mut self, flammability: Flammability, key: &EntityUuid, tick: u64) {
        if self.0 < 0 {
            self.write(flammability, self.0 + 1);
        } else if flammability.is_player {
            let more = if KeyedStream::new(key, tick).unit(FIRE_DRAW) < 0.5 {
                1
            } else {
                2
            };
            self.write(flammability, self.0.saturating_add(more));
        }
    }

    fn ignite(&mut self, flammability: Flammability, ticks: i16) {
        if self.0 < ticks {
            self.write(flammability, ticks);
        }
    }

    fn write(&mut self, flammability: Flammability, ticks: i16) {
        self.0 = if flammability.invulnerable {
            ticks.min(1)
        } else {
            ticks
        };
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
        invulnerable: false,
        burning_time: 1.0,
    };
    const PLAYER: Flammability = Flammability {
        is_player: true,
        ..MOB
    };
    const IMMUNE: Flammability = Flammability {
        fire_immune: true,
        ..MOB
    };
    const CREATIVE: Flammability = Flammability {
        invulnerable: true,
        ..PLAYER
    };
    const fn burning_for(burning_time: f64) -> Flammability {
        Flammability {
            burning_time,
            ..MOB
        }
    }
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
        for (name, body, before, contact, after) in [
            ("a mob ignites at once", MOB, 0, FIRE, 160..=160),
            ("fire keeps a long burn", MOB, 200, FIRE, 200..=200),
            ("a player warms up", PLAYER, -20, FIRE, -19..=-19),
            ("a player ignites", PLAYER, -1, FIRE, 160..=160),
            ("a player heats", PLAYER, 200, FIRE, 201..=202),
            ("lava has no grace", PLAYER, -20, LAVA, 300..=300),
            ("lava on a mob", MOB, 0, LAVA, 300..=300),
            ("immune in fire", IMMUNE, 0, FIRE, 0..=0),
            ("immune in lava", IMMUNE, 0, LAVA, 0..=0),
            ("water on a mob", MOB, 100, WATER, 0..=0),
            ("water on a player", PLAYER, 100, WATER, -20..=-20),
            ("water keeps the grace", PLAYER, -20, WATER, -20..=-20),
            ("fire in water", MOB, 0, FIRE_IN_WATER, 0..=0),
            ("a broken stay", PLAYER, -5, NOTHING, -20..=-20),
            ("a new player", PLAYER, 0, NOTHING, -20..=-20),
            ("a burning player", PLAYER, 5, NOTHING, 5..=5),
            ("creative in fire", CREATIVE, 0, FIRE, 1..=1),
            ("creative in lava", CREATIVE, -20, LAVA, 1..=1),
            ("creative heats", CREATIVE, 150, FIRE, 1..=1),
            ("half a burning time", burning_for(0.5), 0, LAVA, 150..=150),
            (
                "a part of a tick rounds up",
                burning_for(0.001),
                0,
                FIRE,
                1..=1,
            ),
            ("no burning time", burning_for(0.0), 0, LAVA, 0..=0),
            (
                "a long burning time saturates",
                burning_for(1024.0),
                0,
                LAVA,
                i16::MAX..=i16::MAX,
            ),
        ] {
            let mut ticks = FireTicks::new(before);
            ticks.touch(contact, body, &key, 7, Some);
            assert!(after.contains(&ticks.ticks()), "{name}: {ticks:?}");
        }
    }

    #[test]
    fn an_ignition_that_a_caller_cancels_or_changes_decides_the_fire_ticks() {
        let key = EntityUuid::from_u128(1);
        for (name, body, before, contact, answer, offered, after) in [
            ("a cancelled ignition", MOB, 0, FIRE, None, Some(160), 0),
            (
                "a cancelled warm-up",
                PLAYER,
                -1,
                FIRE,
                None,
                Some(160),
                -20,
            ),
            (
                "a cancel keeps a burn",
                MOB,
                100,
                LAVA,
                None,
                Some(300),
                100,
            ),
            ("a changed ignition", MOB, 0, LAVA, Some(40), Some(300), 40),
            ("nothing to offer", MOB, 200, FIRE, None, None, 200),
        ] {
            let mut ticks = FireTicks::new(before);
            let mut asked = None;
            ticks.touch(contact, body, &key, 7, |ignition| {
                asked = Some(ignition);
                answer
            });
            assert_eq!((ticks.ticks(), asked), (after, offered), "{name}");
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

        let mut ticks = FireTicks::new(150);
        let _ = ticks.burn(CREATIVE, false);
        assert_eq!(ticks, FireTicks::new(1));
    }
}
