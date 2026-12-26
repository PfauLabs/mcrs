use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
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
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_replication::wire_id;

use crate::NetworkIds;

const STALE_ROW_MARGIN: f64 = 4.0;

type LivePlayer<'a> = (
    &'a EntityUuid,
    PlayerBody,
    Option<&'a PlayerGameMode>,
    Option<&'a Dying>,
);
type LiveBody<'a> = (&'a Body, &'a EntityType, Option<&'a Attributes>);

#[derive(SystemParam)]
pub struct LiveBodies<'w, 's> {
    grid: Option<Res<'w, BodyGrid>>,
    ids: Option<Res<'w, NetworkIds>>,
    positions: Query<'w, 's, (Entity, &'static Transform), With<Owner>>,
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

    fn players_in(&self, area: Aabb, except: EntityUuid, out: &mut Vec<Aabb>) {
        let largest = Pose::Standing
            .player_dimensions()
            .scaled(Attribute::Scale.definition().range.max as f32);
        let reach = f64::from(largest.width) / 2.0;
        let low = area.min - DVec3::new(reach, f64::from(largest.height), reach);
        let high = area.max + DVec3::new(reach, 0.0, reach);
        for (player, transform) in &self.positions {
            let at = transform.translation;
            if at.cmplt(low).any() || at.cmpgt(high).any() {
                continue;
            }
            let Ok((&key, body, mode, dying)) = self.players.get(player) else {
                continue;
            };
            if key == except
                || mode.is_some_and(|mode| mode.0 == GameMode::Spectator)
                || dying.is_some_and(|dying| dying.state().corpse_removed())
            {
                continue;
            }
            let size = body.dimensions();
            let bounds = Aabb::of_body(at, size.width, size.height);
            if bounds.intersects(&area) {
                out.push(bounds);
            }
        }
    }

    fn body_bounds(&self, entity: Entity) -> Option<Aabb> {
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
        self.players_in(query, except, out);
        if self.ids.is_some() {
            self.near(query, |entity, row| {
                if row.key != except && !row.flags.contains(GridFlags::PLAYER) {
                    out.extend(
                        self.body_bounds(entity)
                            .filter(|bounds| bounds.intersects(&query)),
                    );
                }
            });
        } else if let Some(grid) = &self.grid {
            grid.rows_in(query, |row| {
                if row.key != except && !row.flags.contains(GridFlags::PLAYER) {
                    out.push(row.bounds());
                }
            });
        }
    }
}
