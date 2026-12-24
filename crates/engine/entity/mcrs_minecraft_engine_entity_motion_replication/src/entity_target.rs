use bevy_ecs::{
    entity::Entity,
    query::{Has, QueryData, With},
    system::{Query, Res, SystemParam},
};
use glam::DVec3;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::{Dying, Health, HitTarget};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::{InteractionHeight, InteractionWidth};
use mcrs_minecraft_engine_entity_motion::{Body, body_dimensions};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_replication::wire_id;

use crate::network_ids::NetworkIds;

const STALE_ROW_MARGIN: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct EntityTarget {
    pub hit: HitTarget,
    pub kind: EntityType,
    pub alive: bool,
    pub living: bool,
    pub spectator: bool,
    pub bounds: Aabb,
}

#[derive(QueryData)]
pub(crate) struct PlayerTarget {
    entity: Entity,
    key: &'static EntityUuid,
    transform: &'static Transform,
    body: PlayerBody,
    mode: Option<&'static PlayerGameMode>,
    dying: Has<Dying>,
}

impl PlayerTargetItem<'_, '_> {
    fn target(&self) -> EntityTarget {
        let position = self.transform.translation;
        let dimensions = self.body.dimensions();
        EntityTarget {
            hit: HitTarget {
                entity: self.entity,
                key: *self.key,
                position,
            },
            kind: EntityType::Player,
            alive: !self.dying,
            living: true,
            spectator: self.mode.is_some_and(|mode| mode.0 == GameMode::Spectator),
            bounds: Aabb::of_body(position, dimensions.width, dimensions.height),
        }
    }
}

#[derive(QueryData)]
pub(crate) struct BodyTarget {
    entity: Entity,
    key: &'static EntityUuid,
    kind: &'static EntityType,
    body: &'static Body,
    attributes: Option<&'static Attributes>,
    width: Option<&'static InteractionWidth>,
    height: Option<&'static InteractionHeight>,
    dying: Has<Dying>,
    living: Has<Health>,
}

impl BodyTargetItem<'_, '_> {
    fn bounds(&self, position: DVec3) -> Aabb {
        if *self.kind == EntityType::Interaction {
            let width = self.width.copied().unwrap_or_default().0;
            let height = self.height.copied().unwrap_or_default().0;
            return Aabb::of_body(position, width.max(0.0), height.max(0.0));
        }
        let (width, height) = body_dimensions(*self.kind, self.attributes).map_or_else(
            || {
                let size = EntitySize::of(*self.kind);
                (size.width, size.height)
            },
            |size| (size.width, size.height),
        );
        Aabb::of_body(position, width, height)
    }

    fn target(&self) -> EntityTarget {
        let position = self.body.state().position;
        EntityTarget {
            hit: HitTarget {
                entity: self.entity,
                key: *self.key,
                position,
            },
            kind: *self.kind,
            alive: !self.dying,
            living: self.living,
            spectator: false,
            bounds: self.bounds(position),
        }
    }
}

#[derive(SystemParam)]
pub struct EntityTargets<'w, 's> {
    players: Query<'w, 's, PlayerTarget, With<Owner>>,
    bodies: Query<'w, 's, BodyTarget>,
    ids: Option<Res<'w, NetworkIds>>,
    grid: Option<Res<'w, BodyGrid>>,
}

impl EntityTargets<'_, '_> {
    #[must_use]
    pub fn with_id(&self, id: i32) -> Option<EntityTarget> {
        self.of_entity(self.ids.as_deref()?.get(id)?)
    }

    fn of_entity(&self, entity: Entity) -> Option<EntityTarget> {
        match self.players.get(entity) {
            Ok(player) => Some(player.target()),
            Err(_) => Some(self.bodies.get(entity).ok()?.target()),
        }
    }

    pub fn living_in(&self, area: Aabb, mut each: impl FnMut(EntityTarget)) {
        let (Some(ids), Some(grid)) = (self.ids.as_deref(), self.grid.as_deref()) else {
            return;
        };
        grid.rows_in(area.inflate(DVec3::splat(STALE_ROW_MARGIN)), |row| {
            let target = ids
                .get(wire_id(row.id).0)
                .and_then(|entity| self.of_entity(entity))
                .filter(|target| target.living && target.bounds.intersects(&area));
            if let Some(target) = target {
                each(target);
            }
        });
    }
}
