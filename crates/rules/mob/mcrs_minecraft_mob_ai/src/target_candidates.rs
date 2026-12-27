use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::Candidate;

pub trait TargetCandidates {
    fn candidate(&self, _key: EntityUuid) -> Option<Candidate> {
        None
    }

    fn each_of_types(&self, _bounds: Aabb, _types: &[EntityType], _each: impl FnMut(Candidate)) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoTargets;

impl TargetCandidates for NoTargets {}
