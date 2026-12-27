use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::STALE_ROW_MARGIN;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Candidate;
use mcrs_minecraft_mob_ai::TargetCandidates;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_pose::Pose;

use crate::ai_players::Players;
use crate::ai_players::candidate_flags;
use crate::ai_players::player_row;
use crate::ai_players::visibility;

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
            Option<&'static Pose>,
            Option<&'static ActiveEffects>,
            Option<&'static Slots>,
        ),
    >,
}

impl AiCandidates<'_, '_> {
    pub(crate) fn entity(&self, key: EntityUuid) -> Option<Entity> {
        self.index.get(key)
    }

    pub(crate) fn bounds(&self, mob: Entity) -> Option<Aabb> {
        let (&kind, body, attributes, ..) = self.bodies.get(mob).ok()?;
        let size = body_dimensions(kind, attributes)?;
        Some(Aabb::of_body(
            body.state().position,
            size.width,
            size.height,
        ))
    }

    fn mob(
        &self,
        key: EntityUuid,
        entity: Entity,
        wanted: impl FnOnce(EntityType) -> bool,
    ) -> Option<(Candidate, Aabb)> {
        let (&kind, body, attributes, target, dying, pose, effects, slots) =
            self.bodies.get(entity).ok()?;
        if !wanted(kind) {
            return None;
        }
        let size = body_dimensions(kind, attributes)?;
        let position = body.state().position;
        let candidate = Candidate {
            key,
            kind,
            position,
            eye_height: size.eye_height,
            flags: candidate_flags(None, !dying),
            visibility: visibility(pose == Some(&Pose::Crouching), effects, slots),
            attack_target: target.and_then(|target| target.get()),
        };
        Some((candidate, Aabb::of_body(position, size.width, size.height)))
    }
}

impl TargetCandidates for AiCandidates<'_, '_> {
    fn candidate(&self, key: EntityUuid) -> Option<Candidate> {
        let entity = self.entity(key)?;
        match self.players.get(entity) {
            Ok(player) => Some(player_row(player).into()),
            Err(_) => Some(self.mob(key, entity, |_| true)?.0),
        }
    }

    fn each_of_types(&self, bounds: Aabb, types: &[EntityType], mut each: impl FnMut(Candidate)) {
        if types.contains(&EntityType::Player) {
            self.players
                .iter()
                .for_each(|player| each(player_row(player).into()));
        }
        let rows = bounds.inflate(DVec3::splat(STALE_ROW_MARGIN));
        self.grid.rows_in(rows, |row| {
            let Some(entity) = self.entity(row.key) else {
                return;
            };
            if !self.players.contains(entity)
                && let Some((candidate, body)) =
                    self.mob(row.key, entity, |kind| types.contains(&kind))
                && body.intersects(&bounds)
            {
                each(candidate);
            }
        });
    }
}
