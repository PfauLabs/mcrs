use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::CandidateFlags;
use mcrs_minecraft_mob_ai::TargetCandidates;

#[derive(SystemParam)]
pub(crate) struct AiCandidates<'w, 's> {
    grid: Option<Res<'w, BodyGrid>>,
    index: Res<'w, EntityIndex>,
    bodies: Query<
        'w,
        's,
        (
            &'static EntityType,
            &'static Body,
            Option<&'static Attributes>,
            Option<&'static AttackTarget>,
            Has<Dying>,
        ),
    >,
}

impl AiCandidates<'_, '_> {
    pub(crate) fn entity(&self, key: EntityUuid) -> Option<Entity> {
        self.index.get(key)
    }
}

impl TargetCandidates for AiCandidates<'_, '_> {
    fn candidate(&self, key: EntityUuid) -> Option<Candidate> {
        let (&kind, body, attributes, target, dying) = self.bodies.get(self.entity(key)?).ok()?;
        let marks = [
            (!dying, CandidateFlags::ALIVE),
            (
                target.is_some_and(|target| target.get().is_some()),
                CandidateFlags::HAS_ATTACK_TARGET,
            ),
        ];
        Some(Candidate {
            key,
            kind,
            position: body.state().position,
            eye_height: body_dimensions(kind, attributes)?.eye_height,
            flags: marks
                .into_iter()
                .filter(|(set, _)| *set)
                .fold(CandidateFlags::NONE, |flags, (_, flag)| flags.union(flag)),
            visibility: 1.0,
        })
    }

    fn each_of_types(&self, bounds: Aabb, types: &[EntityType], mut each: impl FnMut(Candidate)) {
        let Some(grid) = &self.grid else {
            return;
        };
        grid.rows_in(bounds, |row| {
            if let Some(candidate) = self.candidate(row.key)
                && types.contains(&candidate.kind)
            {
                each(candidate);
            }
        });
    }
}
