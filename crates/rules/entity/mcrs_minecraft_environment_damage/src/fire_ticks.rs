use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};

const HIT_PERIOD: i32 = 20;
const FIRE_IGNITION: i32 = 160;
const LAVA_IGNITION: i32 = 300;
const PLAYER_GRACE: i32 = 20;
const FIRE_DRAW: u64 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct FireTicks(i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlammableKind {
    Player,
    OtherEntity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lava {
    Inside,
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flammability {
    pub kind: FlammableKind,
    pub fire_immune: bool,
    pub invulnerable: bool,
    pub burning_time: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FireContact {
    pub fire: bool,
    pub lava: bool,
    pub extinguishes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum BurnStep {
    Unhurt,
    Burns,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub enum TouchStep {
    Settled(FireTicks),
    Ignites(IgnitionOffer),
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct IgnitionOffer {
    before: FireTicks,
    warmed: FireTicks,
    ticks: i32,
    contact: FireContact,
    flammability: Flammability,
}

impl IgnitionOffer {
    #[must_use]
    pub const fn ticks(self) -> i32 {
        self.ticks
    }

    #[must_use]
    pub fn settle(self, answer: Option<i32>) -> FireTicks {
        let mut fire = self.warmed;
        match answer {
            Some(ticks) => fire.ignite(self.flammability, ticks),
            None => fire = self.before,
        }
        fire.finish(self.before, self.contact, self.flammability);
        fire
    }
}

impl FireTicks {
    #[must_use]
    pub const fn new(ticks: i32) -> Self {
        Self(ticks)
    }

    #[must_use]
    pub const fn ticks(self) -> i32 {
        self.0
    }

    #[must_use]
    pub const fn is_burning(self) -> bool {
        self.0 > 0
    }

    pub fn burn(&mut self, flammability: Flammability, lava: Lava) -> BurnStep {
        if !self.is_burning() {
            return BurnStep::Unhurt;
        }
        if flammability.fire_immune {
            self.0 = 0;
            return BurnStep::Unhurt;
        }
        let hits = self.0 % HIT_PERIOD == 0 && lava == Lava::Outside;
        self.write(flammability, self.0 - 1);
        if hits {
            BurnStep::Burns
        } else {
            BurnStep::Unhurt
        }
    }

    pub fn touch(
        self,
        contact: FireContact,
        flammability: Flammability,
        key: &EntityUuid,
        tick: u64,
    ) -> TouchStep {
        let mut fire = self;
        let mut ignited = None;
        if !flammability.fire_immune {
            if contact.fire {
                fire.warm_up(flammability, key, tick);
                if fire.0 >= 0 {
                    ignited = Some(FIRE_IGNITION);
                }
            }
            if contact.lava {
                ignited = Some(LAVA_IGNITION);
            }
        }
        if let Some(ticks) = ignited {
            let ticks = libm::ceil(f64::from(ticks) * flammability.burning_time) as i32;
            if fire.0 < ticks {
                return TouchStep::Ignites(IgnitionOffer {
                    before: self,
                    warmed: fire,
                    ticks,
                    contact,
                    flammability,
                });
            }
        }
        fire.finish(self, contact, flammability);
        TouchStep::Settled(fire)
    }

    fn finish(&mut self, before: Self, contact: FireContact, flammability: Flammability) {
        let raised = self.0 > before.0;
        if contact.extinguishes && self.is_burning() {
            self.0 = 0;
        }
        if !self.is_burning() && !raised {
            self.0 = match flammability.kind {
                FlammableKind::Player => -PLAYER_GRACE,
                FlammableKind::OtherEntity => 0,
            };
        }
    }

    fn warm_up(&mut self, flammability: Flammability, key: &EntityUuid, tick: u64) {
        if self.0 < 0 {
            self.write(flammability, self.0 + 1);
        } else if flammability.kind == FlammableKind::Player {
            let more = if KeyedStream::new(key, tick).unit(FIRE_DRAW) < 0.5 {
                1
            } else {
                2
            };
            self.write(flammability, self.0.saturating_add(more));
        }
    }

    fn ignite(&mut self, flammability: Flammability, ticks: i32) {
        if self.0 < ticks {
            self.write(flammability, ticks);
        }
    }

    fn write(&mut self, flammability: Flammability, ticks: i32) {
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
        kind: FlammableKind::OtherEntity,
        fire_immune: false,
        invulnerable: false,
        burning_time: 1.0,
    };
    const PLAYER: Flammability = Flammability {
        kind: FlammableKind::Player,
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
        extinguishes: false,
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
        extinguishes: true,
        ..NOTHING
    };
    const FIRE_IN_WATER: FireContact = FireContact {
        fire: true,
        ..WATER
    };

    #[test]
    fn env_fir_004_to_007_one_contact_step_sets_the_fire_ticks() {
        let key = EntityUuid::from_u128(1);
        for (name, flammability, before, contact, after) in [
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
                "a burn longer than a short",
                burning_for(110.0),
                0,
                LAVA,
                33_000..=33_000,
            ),
            (
                "the longest burning time",
                burning_for(1024.0),
                0,
                LAVA,
                307_200..=307_200,
            ),
        ] {
            let ticks = match FireTicks::new(before).touch(contact, flammability, &key, 7) {
                TouchStep::Settled(ticks) => ticks,
                TouchStep::Ignites(offer) => offer.settle(Some(offer.ticks())),
            };
            assert!(after.contains(&ticks.ticks()), "{name}: {ticks:?}");
        }
    }

    #[test]
    fn an_ignition_that_a_caller_cancels_or_changes_decides_the_fire_ticks() {
        let key = EntityUuid::from_u128(1);
        for (name, flammability, before, contact, answer, offered, after) in [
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
            let (ticks, asked) = match FireTicks::new(before).touch(contact, flammability, &key, 7)
            {
                TouchStep::Settled(ticks) => (ticks, None),
                TouchStep::Ignites(offer) => (offer.settle(answer), Some(offer.ticks())),
            };
            assert_eq!((ticks.ticks(), asked), (after, offered), "{name}");
        }
    }

    #[test]
    fn env_fir_002_a_burn_hits_each_twenty_ticks_outside_lava() {
        let hits = |ignited: i32, flammability, lava| {
            let mut ticks = FireTicks::new(ignited);
            let mut hits = Vec::new();
            for tick in 1..=ignited {
                if ticks.burn(flammability, lava) == BurnStep::Burns {
                    hits.push(tick);
                }
            }
            assert_eq!(ticks, FireTicks::default());
            hits
        };
        let schedule = vec![1, 21, 41, 61, 81, 101, 121, 141];
        assert_eq!(hits(160, MOB, Lava::Outside), schedule);
        assert_eq!(hits(160, PLAYER, Lava::Outside), schedule);
        assert_eq!(hits(160, MOB, Lava::Inside), []);
        assert_eq!(hits(160, IMMUNE, Lava::Outside), []);

        let mut ticks = FireTicks::new(150);
        let _ = ticks.burn(CREATIVE, Lava::Outside);
        assert_eq!(ticks, FireTicks::new(1));
    }
}
