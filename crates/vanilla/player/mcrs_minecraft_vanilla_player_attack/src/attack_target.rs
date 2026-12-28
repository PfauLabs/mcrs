use bevy_ecs::{
    entity::Entity,
    query::{Has, QueryData, With},
    system::{Query, Res, SystemParam},
};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::{Contacts, entity_bounds};
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_query::NearbyEntities;
use mcrs_minecraft_engine_health::{Dying, Health};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::{ClientLevel, PlayerShape, TeleportSync};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};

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
    shape: PlayerShape,
    mode: Option<&'static PlayerGameMode>,
    dying: Has<Dying>,
}

impl PlayerTargetItem<'_, '_> {
    fn target(&self) -> Target {
        let position = self.transform.translation;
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
            bounds: self.shape.bounds(position),
        }
    }
}

#[derive(QueryData)]
pub(crate) struct TargetedEntity {
    entity: Entity,
    key: &'static EntityUuid,
    kind: &'static EntityType,
    transform: &'static Transform,
    attributes: Option<&'static Attributes>,
    dying: Has<Dying>,
    living: Has<Health>,
}

impl TargetedEntityItem<'_, '_> {
    fn target(&self) -> Option<Target> {
        let bounds = entity_bounds(self.transform.translation, *self.kind, self.attributes)?;
        Some(Target {
            hit: HitTarget {
                entity: self.entity,
                key: *self.key,
                position: self.transform.translation,
            },
            kind: *self.kind,
            alive: !self.dying,
            living: self.living,
            spectator: false,
            bounds,
        })
    }
}

#[derive(SystemParam)]
pub(crate) struct Targets<'w, 's> {
    players: Query<'w, 's, PlayerTarget, With<Owner>>,
    entities: Query<'w, 's, TargetedEntity, With<Contacts>>,
    teleports: Query<'w, 's, &'static TeleportSync>,
    ids: Option<Res<'w, NetworkIds>>,
    live: NearbyEntities<'w, 's>,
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
            Err(_) => self.entities.get(entity).ok()?.target(),
        }
    }

    pub(crate) fn living_players(&self, area: Aabb, mut each: impl FnMut(Target)) {
        self.live.players_near(area, |player| {
            self.living(player, area).into_iter().for_each(&mut each);
        });
    }

    pub(crate) fn living_mobs(&self, area: Aabb, mut each: impl FnMut(Target)) {
        self.live.mobs_near(area, |mob| {
            self.living(mob, area).into_iter().for_each(&mut each);
        });
    }

    fn living(&self, entity: Entity, area: Aabb) -> Option<Target> {
        self.of_entity(entity)
            .filter(|target| target.living && target.bounds.intersects(&area))
    }
}
