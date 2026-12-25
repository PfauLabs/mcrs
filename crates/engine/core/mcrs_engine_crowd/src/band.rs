use mcrs_minecraft_entity_key::{EntityId, mix};

const NEAR_RANKS: usize = 32;
const MIDDLE_RANKS: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Band {
    Near,
    Middle,
    Far,
}

impl Band {
    pub const ALL: [Self; 3] = [Self::Near, Self::Middle, Self::Far];

    const fn interval(self) -> u64 {
        match self {
            Self::Near => 2,
            Self::Middle => 4,
            Self::Far => 8,
        }
    }

    #[inline]
    #[must_use]
    pub fn is_due(self, subject: EntityId, tick: u64) -> bool {
        tick.wrapping_add(mix(subject.0)) & (self.interval() - 1) == 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pace {
    #[default]
    Full,
    ByRank,
}

impl Pace {
    pub(crate) fn after(self, in_reach: usize, full_rate: usize) -> Self {
        let stays =
            self == Self::ByRank && in_reach.saturating_mul(8) >= full_rate.saturating_mul(7);
        if in_reach > full_rate || stays {
            Self::ByRank
        } else {
            Self::Full
        }
    }

    pub(crate) fn band(self, rank: usize, held: Option<Band>) -> Band {
        if self == Self::Full {
            return Band::Near;
        }
        let passes = |border: usize, inner: Band| {
            let slack = border / 8;
            rank >= match held {
                None => border,
                Some(held) if held <= inner => border + slack,
                Some(_) => border - slack,
            }
        };
        if passes(MIDDLE_RANKS, Band::Middle) {
            Band::Far
        } else if passes(NEAR_RANKS, Band::Near) {
            Band::Middle
        } else {
            Band::Near
        }
    }
}
