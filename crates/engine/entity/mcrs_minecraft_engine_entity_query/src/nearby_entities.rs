use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::query::QueryData;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::Marker;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::entity_bounds;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_section::ColumnIndex;
use mcrs_minecraft_engine_section::ColumnSections;
use mcrs_minecraft_engine_section::LargestEntity;
use mcrs_minecraft_engine_section::SectionEntities;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::BlocksPlacement;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_voxel::ColumnPos;
use mcrs_voxel::SectionPos;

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
type Blocker = (With<BlocksPlacement>, With<Contacts>, Without<Owner>);

#[derive(SystemParam)]
pub struct NearbyEntities<'w, 's> {
    dimensions: Query<'w, 's, &'static ColumnIndex>,
    columns: Query<'w, 's, &'static ColumnSections>,
    holding: Query<'w, 's, &'static SectionEntities>,
    largest: Res<'w, LargestEntity>,
    positions: Query<'w, 's, (Entity, &'static Transform), With<Owner>>,
    players: Query<'w, 's, LivePlayer<'static>, With<Owner>>,
    entities: Query<'w, 's, NearbyEntity<'static>, Blocker>,
    living: Query<'w, 's, (), (With<Gait>, Without<Owner>)>,
    kinds: Query<'w, 's, &'static EntityType, Without<Owner>>,
}

struct Reach {
    low: DVec3,
    high: DVec3,
}

impl Reach {
    fn grown(area: Aabb, width: f32, height: f32) -> Self {
        let half = f64::from(width) / 2.0;
        Self {
            low: area.min - DVec3::new(half, f64::from(height), half),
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
        let scale = Attribute::Scale.definition().range.max as f32;
        let size = EntitySize::of(EntityType::Player);
        let reach = Reach::grown(area, size.width * scale, size.height * scale);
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
        self.candidates(area, |entity| {
            if self.living.contains(entity) {
                each(entity);
            }
        });
    }

    pub fn of_types_near(&self, area: Aabb, types: &[EntityType], mut each: impl FnMut(Entity)) {
        self.candidates(area, |entity| {
            if self
                .kinds
                .get(entity)
                .is_ok_and(|kind| types.contains(kind))
            {
                each(entity);
            }
        });
    }

    fn candidates(&self, area: Aabb, mut each: impl FnMut(Entity)) {
        let Ok(index) = self.dimensions.single() else {
            return;
        };
        let reach = Reach::grown(area, self.largest.width, self.largest.height);
        let (low, high) = (SectionPos::from(reach.low), SectionPos::from(reach.high));
        for x in low.x..=high.x {
            for z in low.z..=high.z {
                let Some(column) = index
                    .get(&ColumnPos::new(x, z))
                    .and_then(|slot| self.columns.get(slot.entity).ok())
                else {
                    continue;
                };
                for section in column.loaded_between(low.y, high.y) {
                    if let Ok(held) = self.holding.get(section) {
                        held.iter().copied().for_each(&mut each);
                    }
                }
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
        self.candidates(query, |entity| {
            let Ok((&key, transform, &kind, attributes, marker)) = self.entities.get(entity) else {
                return;
            };
            if key != except && !marker.is_some_and(|marker| marker.0) {
                occupy(entity_bounds(transform.translation, kind, attributes));
            }
        });
    }
}
