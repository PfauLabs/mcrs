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
use mcrs_minecraft_engine_entity_motion::{Body, body_dimensions};
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::{ClientLevel, PlayerBody, TeleportSync};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_replication::wire_id;

const STALE_ROW_MARGIN: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetClass {
    Invalid,
    Ignored,
    Attackable,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Target {
    pub(crate) hit: HitTarget,
    pub(crate) kind: EntityType,
    pub(crate) alive: bool,
    pub(crate) living: bool,
    pub(crate) spectator: bool,
    pub(crate) bounds: Aabb,
}

impl Target {
    pub(crate) fn class(&self) -> TargetClass {
        match self.kind {
            EntityType::Item
            | EntityType::ExperienceOrb
            | EntityType::Arrow
            | EntityType::SpectralArrow
            | EntityType::Trident => TargetClass::Invalid,
            EntityType::FallingBlock | EntityType::FireworkRocket | EntityType::EyeOfEnder => {
                TargetClass::Ignored
            }
            _ => TargetClass::Attackable,
        }
    }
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
    fn target(&self) -> Target {
        let position = self.transform.translation;
        let dimensions = self.body.dimensions();
        Target {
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
    dying: Has<Dying>,
    living: Has<Health>,
}

impl BodyTargetItem<'_, '_> {
    fn target(&self) -> Option<Target> {
        let position = self.body.state().position;
        let dimensions = body_dimensions(*self.kind, self.attributes)?;
        Some(Target {
            hit: HitTarget {
                entity: self.entity,
                key: *self.key,
                position,
            },
            kind: *self.kind,
            alive: !self.dying,
            living: self.living,
            spectator: false,
            bounds: Aabb::of_body(position, dimensions.width, dimensions.height),
        })
    }
}

#[derive(SystemParam)]
pub(crate) struct Targets<'w, 's> {
    players: Query<'w, 's, PlayerTarget, With<Owner>>,
    bodies: Query<'w, 's, BodyTarget>,
    teleports: Query<'w, 's, &'static TeleportSync>,
    ids: Option<Res<'w, NetworkIds>>,
    grid: Option<Res<'w, BodyGrid>>,
}

impl Targets<'_, '_> {
    pub(crate) fn named_by(&self, sender: Entity, id: i32) -> Option<Target> {
        let target = self.of_entity(self.ids.as_deref()?.get(id)?)?;
        (target.kind == EntityType::Player || self.client_level(sender) == ClientLevel::Current)
            .then_some(target)
    }

    pub(crate) fn client_level(&self, sender: Entity) -> ClientLevel {
        self.teleports
            .get(sender)
            .map_or(ClientLevel::Current, TeleportSync::client_level)
    }

    fn of_entity(&self, entity: Entity) -> Option<Target> {
        match self.players.get(entity) {
            Ok(player) => Some(player.target()),
            Err(_) => self.bodies.get(entity).ok()?.target(),
        }
    }

    pub(crate) fn living_in(&self, area: Aabb, mut each: impl FnMut(Target)) {
        let Some(grid) = self.grid.as_deref().filter(|grid| !grid.is_empty()) else {
            self.players
                .iter()
                .map(|player| player.target())
                .filter(|target| target.bounds.intersects(&area))
                .for_each(each);
            return;
        };
        let Some(ids) = self.ids.as_deref() else {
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
