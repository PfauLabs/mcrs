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
use mcrs_minecraft_mob_ai::PlayerFlags;
use mcrs_minecraft_mob_ai::TargetCandidates;

use crate::ai_players::Players;
use crate::ai_players::player_row;

#[derive(SystemParam)]
pub(crate) struct AiCandidates<'w, 's> {
    grid: Res<'w, BodyGrid>,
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

    fn mob(
        &self,
        key: EntityUuid,
        entity: Entity,
        wanted: impl FnOnce(EntityType) -> bool,
    ) -> Option<Candidate> {
        let (&kind, body, attributes, target, dying) = self.bodies.get(entity).ok()?;
        if !wanted(kind) {
            return None;
        }
        Some(Candidate {
            key,
            kind,
            position: body.state().position,
            eye_height: body_dimensions(kind, attributes)?.eye_height,
            flags: if dying {
                PlayerFlags::NONE
            } else {
                PlayerFlags::ALIVE
            },
            visibility: 1.0,
            attack_target: target.and_then(|target| target.get()),
        })
    }
}

impl TargetCandidates for AiCandidates<'_, '_> {
    fn candidate(&self, key: EntityUuid) -> Option<Candidate> {
        let entity = self.entity(key)?;
        match self.players.get(entity) {
            Ok(player) => Some(player_row(player).into()),
            Err(_) => self.mob(key, entity, |_| true),
        }
    }

    fn each_of_types(&self, bounds: Aabb, types: &[EntityType], mut each: impl FnMut(Candidate)) {
        self.grid.rows_in(bounds, |row| {
            if let Some(entity) = self.entity(row.key)
                && let Some(candidate) = self.mob(row.key, entity, |kind| types.contains(&kind))
            {
                each(candidate);
            }
        });
    }
}
