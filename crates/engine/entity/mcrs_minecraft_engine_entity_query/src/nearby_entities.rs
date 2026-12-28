use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::query::QueryData;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemChangeTick;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::Ref;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::Marker;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::entity_bounds;
use mcrs_minecraft_engine_entity_motion_state::StrayedBodies;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::BlocksPlacement;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_pose::Pose;

type LivePlayer<'a> = (
    Entity,
    &'a EntityUuid,
    PlayerShape,
    Option<&'a PlayerGameMode>,
    Option<&'a Dying>,
    Has<BlocksPlacement>,
);
type PlayerOf<'a> = <LivePlayer<'static> as QueryData>::Item<'a, 'a>;
type NearbyEntity<'a> = (
    &'a EntityUuid,
    &'a Transform,
    &'a EntityType,
    Option<&'a Attributes>,
    Option<&'a Marker>,
);
type Blocker = (With<BlocksPlacement>, With<Contacts>);
type OffGridBlocker = (With<BlocksPlacement>, With<Contacts>, Without<Gait>);

#[derive(SystemParam)]
pub struct NearbyEntities<'w, 's> {
    grid: Option<Res<'w, BodyGrid>>,
    strayed: Option<Res<'w, StrayedBodies>>,
    positions: Query<'w, 's, (Entity, &'static Transform), With<Owner>>,
    players: Query<'w, 's, LivePlayer<'static>, With<Owner>>,
    entities: Query<'w, 's, NearbyEntity<'static>, Blocker>,
    blockers: Query<'w, 's, (Entity, &'static Transform, &'static EntityType), OffGridBlocker>,
    living: Query<'w, 's, (Entity, Ref<'static, Transform>), With<Gait>>,
    ticks: SystemChangeTick,
}

struct Reach {
    low: DVec3,
    high: DVec3,
}

impl Reach {
    fn of(area: Aabb, width: f32, height: f32) -> Self {
        let scale = Attribute::Scale.definition().range.max;
        let half = f64::from(width) * scale / 2.0;
        Self {
            low: area.min - DVec3::new(half, f64::from(height) * scale, half),
            high: area.max + DVec3::new(half, 0.0, half),
        }
    }

    fn holds(&self, position: DVec3) -> bool {
        position.cmpge(self.low).all() && position.cmple(self.high).all()
    }
}

impl NearbyEntities<'_, '_> {
    pub fn players_near(&self, area: Aabb, mut each: impl FnMut(Entity)) {
        self.located_players(area, |(player, ..), _| each(player));
    }

    fn located_players(&self, area: Aabb, mut each: impl FnMut(PlayerOf<'_>, DVec3)) {
        let standing = Pose::Standing.player_dimensions();
        let reach = Reach::of(area, standing.width, standing.height);
        for (player, transform) in &self.positions {
            let at = transform.translation;
            if !reach.holds(at) {
                continue;
            }
            if let Ok(found) = self.players.get(player)
                && !found.4.is_some_and(|dying| dying.state().corpse_removed())
            {
                each(found, at);
            }
        }
    }

    pub fn mobs_near(&self, area: Aabb, mut each: impl FnMut(Entity)) {
        let strayed = self.strayed.as_deref();
        let listed = |entity| strayed.is_some_and(|strayed| strayed.contains(entity));
        let written = |transform: Ref<Transform>| {
            strayed.is_some_and(|strayed| {
                strayed.written_after_step(transform.last_changed(), self.ticks.this_run())
            })
        };
        if let Some(grid) = self.grid.as_deref() {
            grid.rows_in(area.inflate(DVec3::splat(StrayedBodies::DRIFT)), |row| {
                if row.flags.contains(GridFlags::PLAYER) {
                    return;
                }
                if let Some(entity) = Entity::try_from_bits(row.host)
                    && !listed(entity)
                    && !self
                        .living
                        .get(entity)
                        .is_ok_and(|(_, transform)| written(transform))
                {
                    each(entity);
                }
            });
        }
        strayed
            .into_iter()
            .flat_map(StrayedBodies::entities)
            .for_each(&mut each);
        for (entity, transform) in &self.living {
            if !listed(entity) && written(transform) {
                each(entity);
            }
        }
    }
}

impl Occupants for NearbyEntities<'_, '_> {
    fn occupants(&self, query: Aabb, except: EntityUuid, out: &mut Vec<Aabb>) {
        let mut occupy = |bounds: Option<Aabb>| {
            out.extend(bounds.filter(|bounds| bounds.intersects(&query)));
        };
        self.located_players(query, |(_, &key, shape, mode, _, blocker), at| {
            let blocks =
                blocker && key != except && mode.is_none_or(|mode| mode.0 != GameMode::Spectator);
            occupy(blocks.then(|| shape.bounds(at)));
        });
        let other = |(&key, transform, &kind, attributes, marker): (
            _,
            &Transform,
            _,
            _,
            Option<&Marker>,
        )| {
            (key != except && !marker.is_some_and(|marker| marker.0))
                .then(|| entity_bounds(transform.translation, kind, attributes))
                .flatten()
        };
        self.mobs_near(query, |mob| {
            occupy(self.entities.get(mob).ok().and_then(other));
        });
        for (blocker, transform, &kind) in &self.blockers {
            let size = EntitySize::of(kind);
            let reach = Reach::of(query, size.width, size.height);
            if reach.holds(transform.translation) {
                occupy(self.entities.get(blocker).ok().and_then(other));
            }
        }
    }
}
