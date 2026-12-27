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

use crate::ai_players::AiPlayers;
use crate::ai_players::Players;

#[derive(SystemParam)]
pub(crate) struct AiCandidates<'w, 's> {
    grid: Option<Res<'w, BodyGrid>>,
    index: Res<'w, EntityIndex>,
    players: Players<'w, 's>,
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

    fn mob(&self, key: EntityUuid) -> Option<Candidate> {
        let (&kind, body, attributes, target, dying) = self.bodies.get(self.entity(key)?).ok()?;
        Some(Candidate {
            key,
            kind,
            position: body.state().position,
            eye_height: body_dimensions(kind, attributes)?.eye_height,
            flags: if dying {
                CandidateFlags::NONE
            } else {
                CandidateFlags::ALIVE
            },
            visibility: 1.0,
            attack_target: target.and_then(|target| target.get()),
        })
    }
}

impl TargetCandidates for AiCandidates<'_, '_> {
    fn candidate(&self, key: EntityUuid) -> Option<Candidate> {
        AiPlayers(&self.players)
            .player(key)
            .map(Candidate::from)
            .or_else(|| self.mob(key))
    }

    fn each_of_types(&self, bounds: Aabb, types: &[EntityType], mut each: impl FnMut(Candidate)) {
        let Some(grid) = &self.grid else {
            return;
        };
        grid.rows_in(bounds, |row| {
            if let Some(candidate) = self.mob(row.key)
                && types.contains(&candidate.kind)
            {
                each(candidate);
            }
        });
    }
}
