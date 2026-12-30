use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::CandidateState;
use crate::PlayerRow;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub key: EntityUuid,
    pub kind: EntityType,
    pub position: DVec3,
    pub eye_height: f32,
    pub state: CandidateState,
    pub visibility: f32,
    pub attack_target: Option<EntityUuid>,
}

impl Candidate {
    #[must_use]
    pub fn eye(&self) -> DVec3 {
        self.position + DVec3::Y * f64::from(self.eye_height)
    }
}

impl From<PlayerRow> for Candidate {
    fn from(row: PlayerRow) -> Self {
        Self {
            key: row.key,
            kind: EntityType::Player,
            position: row.position,
            eye_height: row.eye_height,
            state: row.state,
            visibility: row.visibility,
            attack_target: None,
        }
    }
}

pub trait TargetCandidates {
    fn candidate(&self, _key: EntityUuid) -> Option<Candidate> {
        None
    }

    fn each_of_types(&self, _bounds: Aabb, _types: &[EntityType], _each: impl FnMut(Candidate)) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoTargets;

impl TargetCandidates for NoTargets {}
