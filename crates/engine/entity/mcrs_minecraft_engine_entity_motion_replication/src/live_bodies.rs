use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::body_dimensions;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_replication::wire_id;

use crate::NetworkIds;

const STALE_ROW_MARGIN: f64 = 4.0;

type LivePlayer<'a> = (&'a Transform, PlayerBody, Option<&'a PlayerGameMode>);
type LiveBody<'a> = (&'a Body, &'a EntityType, Option<&'a Attributes>);

#[derive(SystemParam)]
pub struct LiveBodies<'w, 's> {
    grid: Option<Res<'w, BodyGrid>>,
    ids: Option<Res<'w, NetworkIds>>,
    players: Query<'w, 's, LivePlayer<'static>, With<Owner>>,
    bodies: Query<'w, 's, LiveBody<'static>>,
}

impl LiveBodies<'_, '_> {
    pub fn near(&self, area: Aabb, mut each: impl FnMut(Entity, &GridRow)) {
        let (Some(ids), Some(grid)) = (self.ids.as_deref(), self.grid.as_deref()) else {
            return;
        };
        grid.rows_in(area.inflate(DVec3::splat(STALE_ROW_MARGIN)), |row| {
            if let Some(entity) = ids.get(wire_id(row.id).0) {
                each(entity, row);
            }
        });
    }

    fn occupied(&self, entity: Entity) -> Option<Aabb> {
        if let Ok((transform, body, mode)) = self.players.get(entity) {
            let size = body.dimensions();
            return mode
                .is_none_or(|mode| mode.0 != GameMode::Spectator)
                .then(|| Aabb::of_body(transform.translation, size.width, size.height));
        }
        let (body, &kind, attributes) = self.bodies.get(entity).ok()?;
        let size = body_dimensions(kind, attributes)?;
        Some(Aabb::of_body(
            body.state().position,
            size.width,
            size.height,
        ))
    }
}

impl BodyView for LiveBodies<'_, '_> {
    fn colliders(&self, query: Aabb, mover: EntityUuid, out: &mut Vec<EntityCollider>) {
        if let Some(grid) = &self.grid {
            grid.colliders(query, mover, out);
        }
    }

    fn neighbours(&self, of: &GridRow, out: &mut Vec<GridRow>) {
        if let Some(grid) = &self.grid {
            grid.neighbours(of, out);
        }
    }

    fn occupants(&self, query: Aabb, except: EntityUuid, out: &mut Vec<Aabb>) {
        self.near(query, |entity, row| {
            if row.key != except {
                out.extend(
                    self.occupied(entity)
                        .filter(|bounds| bounds.intersects(&query)),
                );
            }
        });
    }
}
