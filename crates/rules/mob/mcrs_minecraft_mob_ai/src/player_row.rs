use glam::DVec3;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerRow {
    pub player: EntityId,
    pub key: EntityUuid,
    pub position: DVec3,
    pub eye_height: f32,
    pub state: CandidateState,
    pub visibility: f32,
    pub vehicle: Option<EntityUuid>,
}

impl PlayerRow {
    #[must_use]
    pub fn eye(&self) -> DVec3 {
        DVec3::new(
            self.position.x,
            self.position.y + f64::from(self.eye_height),
            self.position.z,
        )
    }

    #[must_use]
    pub fn is_qualified(&self) -> bool {
        self.state.is_qualified()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CandidateState(u8);

impl CandidateState {
    pub const NONE: Self = Self(0);
    pub const ALIVE: Self = Self(1);
    pub const SPECTATOR: Self = Self(1 << 1);
    pub const INVULNERABLE: Self = Self(1 << 2);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn is_qualified(self) -> bool {
        self.contains(Self::ALIVE) && !self.contains(Self::SPECTATOR)
    }
}

pub trait PlayerRows {
    fn players(&self) -> impl Iterator<Item = PlayerRow>;
}

impl PlayerRows for [PlayerRow] {
    fn players(&self) -> impl Iterator<Item = PlayerRow> {
        self.iter().copied()
    }
}
