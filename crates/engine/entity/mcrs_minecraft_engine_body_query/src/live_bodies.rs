use bevy_ecs::entity::Entity;
use bevy_ecs::query::QueryData;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::BlocksPlacement;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::body_bounds;
use mcrs_minecraft_engine_entity_motion_state::StrayedBodies;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_pose::Pose;

type LivePlayer<'a> = (
    Entity,
    &'a EntityUuid,
    PlayerBody,
    Option<&'a PlayerGameMode>,
    Option<&'a Dying>,
);
type PlayerOf<'a> = <LivePlayer<'static> as QueryData>::Item<'a, 'a>;
type LiveBody<'a> = (
    &'a EntityUuid,
    &'a Body,
    &'a EntityType,
    Option<&'a Attributes>,
);
type OffGridBlocker = (With<BlocksPlacement>, Without<Gait>);

#[derive(SystemParam)]
pub struct LiveBodies<'w, 's> {
    grid: Option<Res<'w, BodyGrid>>,
    mobs: Option<Res<'w, MobIndex>>,
    strayed: Option<Res<'w, StrayedBodies>>,
    positions: Query<'w, 's, (Entity, &'static Transform), With<Owner>>,
    players: Query<'w, 's, LivePlayer<'static>, With<Owner>>,
    bodies: Query<'w, 's, LiveBody<'static>>,
    blockers: Query<'w, 's, LiveBody<'static>, OffGridBlocker>,
}

impl LiveBodies<'_, '_> {
    pub fn near(&self, area: Aabb, mut each: impl FnMut(Entity)) {
        self.players_near(area, |(player, ..), _| each(player));
        self.mobs_near(area, each);
    }

    fn players_near(&self, area: Aabb, mut each: impl FnMut(PlayerOf<'_>, DVec3)) {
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
            if let Ok(found) = self.players.get(player)
                && !found.4.is_some_and(|dying| dying.state().corpse_removed())
            {
                each(found, at);
            }
        }
    }

    fn mobs_near(&self, area: Aabb, mut each: impl FnMut(Entity)) {
        let strayed = self.strayed.as_deref();
        if let (Some(grid), Some(mobs)) = (self.grid.as_deref(), self.mobs.as_deref()) {
            grid.rows_in(area.inflate(DVec3::splat(StrayedBodies::DRIFT)), |row| {
                if row.flags.contains(GridFlags::PLAYER) {
                    return;
                }
                if let Some(mob) = mobs.get(row.key)
                    && !strayed.is_some_and(|strayed| strayed.contains(mob))
                {
                    each(mob);
                }
            });
        }
        strayed
            .into_iter()
            .flat_map(StrayedBodies::entities)
            .for_each(each);
    }
}

impl Occupants for LiveBodies<'_, '_> {
    fn occupants(&self, query: Aabb, except: EntityUuid, out: &mut Vec<Aabb>) {
        let mut occupy = |bounds: Option<Aabb>| {
            out.extend(bounds.filter(|bounds| bounds.intersects(&query)));
        };
        self.players_near(query, |(_, &key, body, mode, _), at| {
            let blocks = key != except && mode.is_none_or(|mode| mode.0 != GameMode::Spectator);
            occupy(blocks.then(|| body.bounds(at)));
        });
        let other = |(&key, body, &kind, attributes): (_, _, _, _)| {
            (key != except)
                .then(|| body_bounds(body, kind, attributes))
                .flatten()
        };
        self.mobs_near(query, |mob| {
            occupy(self.bodies.get(mob).ok().and_then(other));
        });
        for blocker in &self.blockers {
            occupy(other(blocker));
        }
    }
}
