use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::PlayerFlags;
use crate::PlayerRow;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub key: EntityUuid,
    pub kind: EntityType,
    pub position: DVec3,
    pub eye_height: f32,
    pub flags: CandidateFlags,
    pub visibility: f32,
}

impl Candidate {
    #[must_use]
    pub fn eye(&self) -> DVec3 {
        self.position + DVec3::Y * f64::from(self.eye_height)
    }
}

impl From<PlayerRow> for Candidate {
    fn from(row: PlayerRow) -> Self {
        let marks = [
            (PlayerFlags::ALIVE, CandidateFlags::ALIVE),
            (PlayerFlags::SPECTATOR, CandidateFlags::SPECTATOR),
            (PlayerFlags::INVULNERABLE, CandidateFlags::INVULNERABLE),
        ];
        let flags = marks
            .into_iter()
            .filter(|(flag, _)| row.flags.contains(*flag))
            .fold(CandidateFlags::NONE, |flags, (_, flag)| flags.union(flag));
        Self {
            key: row.key,
            kind: EntityType::Player,
            position: row.position,
            eye_height: row.eye_height,
            flags,
            visibility: row.visibility,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CandidateFlags(u8);

impl CandidateFlags {
    pub const NONE: Self = Self(0);
    pub const ALIVE: Self = Self(1);
    pub const SPECTATOR: Self = Self(1 << 1);
    pub const INVULNERABLE: Self = Self(1 << 2);
    pub const BABY: Self = Self(1 << 3);
    pub const IN_WATER: Self = Self(1 << 4);
    pub const HAS_ATTACK_TARGET: Self = Self(1 << 5);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
