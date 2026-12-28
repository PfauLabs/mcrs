use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_entity_motion::entity_dimensions;
use mcrs_minecraft_engine_entity_query::NearbyEntities;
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
use crate::ai_players::candidate_state;
use crate::ai_players::player_row;
use crate::ai_players::visibility;

#[derive(SystemParam)]
pub(crate) struct AiCandidates<'w, 's> {
    index: Res<'w, EntityIndex>,
    players: Players<'w, 's>,
    live: NearbyEntities<'w, 's>,
    entities: Query<
        'w,
        's,
        (
            &'static EntityUuid,
            &'static EntityType,
            &'static Transform,
            Option<&'static Attributes>,
            Option<&'static AttackTarget>,
            Has<Health>,
            Has<Dying>,
            Option<&'static Pose>,
            Option<&'static ActiveEffects>,
            Option<&'static Slots>,
        ),
        With<Contacts>,
    >,
}

impl AiCandidates<'_, '_> {
    pub(crate) fn entity(&self, key: EntityUuid) -> Option<Entity> {
        self.index.get(key)
    }

    pub(crate) fn bounds(&self, mob: Entity) -> Option<Aabb> {
        let (_, &kind, transform, attributes, ..) = self.entities.get(mob).ok()?;
        let size = entity_dimensions(kind, attributes)?;
        Some(Aabb::of_entity(
            transform.translation,
            size.width,
            size.height,
        ))
    }

    pub(crate) fn mob(
        &self,
        entity: Entity,
        wanted: impl FnOnce(EntityType, Aabb) -> bool,
    ) -> Option<Candidate> {
        let (&key, &kind, transform, attributes, target, living, dying, pose, effects, slots) =
            self.entities.get(entity).ok()?;
        let size = entity_dimensions(kind, attributes)?;
        let position = transform.translation;
        if !wanted(kind, Aabb::of_entity(position, size.width, size.height)) {
            return None;
        }
        Some(Candidate {
            key,
            kind,
            position,
            eye_height: size.eye_height,
            state: candidate_state(None, living && !dying),
            visibility: visibility(pose == Some(&Pose::Crouching), effects, slots),
            attack_target: target.and_then(|target| target.get()),
        })
    }
}

impl TargetCandidates for AiCandidates<'_, '_> {
    fn candidate(&self, key: EntityUuid) -> Option<Candidate> {
        let entity = self.entity(key)?;
        match self.players.get(entity) {
            Ok(player) => Some(player_row(player).into()),
            Err(_) => self.mob(entity, |_, _| true),
        }
    }

    fn each_of_types(&self, bounds: Aabb, types: &[EntityType], mut each: impl FnMut(Candidate)) {
        if types.contains(&EntityType::Player) {
            self.players
                .iter()
                .for_each(|player| each(player_row(player).into()));
        }
        if types.iter().all(|&kind| kind == EntityType::Player) {
            return;
        }
        self.live.mobs_near(bounds, |entity| {
            if !self.players.contains(entity)
                && let Some(candidate) = self.mob(entity, |kind, found| {
                    types.contains(&kind) && found.intersects(&bounds)
                })
            {
                each(candidate);
            }
        });
    }
}
