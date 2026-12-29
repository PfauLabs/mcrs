use glam::DVec3;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::visible_reach;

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
    fn player(&self, id: EntityId) -> Option<PlayerRow>;

    fn visible_near(&self, position: DVec3, range: f64) -> impl Iterator<Item = PlayerRow>;
}

impl PlayerRows for [PlayerRow] {
    fn player(&self, id: EntityId) -> Option<PlayerRow> {
        self.iter().find(|row| row.player == id).copied()
    }

    fn visible_near(&self, position: DVec3, range: f64) -> impl Iterator<Item = PlayerRow> {
        self.iter()
            .filter(move |row| {
                let reach = visible_reach(range, row.visibility);
                row.state.is_qualified() && row.position.distance_squared(position) <= reach * reach
            })
            .copied()
    }
}
