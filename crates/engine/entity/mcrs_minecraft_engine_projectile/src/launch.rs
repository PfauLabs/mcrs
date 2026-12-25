use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::observer::On;
use bevy_ecs::query::Has;
use bevy_ecs::system::{Commands, Query};
use glam::DVec3;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_engine_entity_motion_replication::{Appearance, network_id};
use mcrs_minecraft_engine_entity_motion_state::{MotionId, StepOutcome};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_projectile::{Flight, facing};
use mcrs_minecraft_replication::SpawnLook;

use crate::projectile::{Launcher, Projectile};
use crate::weightless::Weightless;

const DEFAULT_LIFETIME: u32 = 1200;
const MAX_COORDINATE: f64 = 3.0e7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub position: DVec3,
    pub velocity: DVec3,
    pub flight: Flight,
    pub lifetime: u32,
}

impl Launch {
    #[must_use]
    pub const fn new(flight: Flight, position: DVec3, velocity: DVec3) -> Self {
        Self {
            position,
            velocity,
            flight,
            lifetime: DEFAULT_LIFETIME,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = Launched)]
pub struct LaunchedBy(pub Entity);

#[derive(Component, Debug, Default, PartialEq, Eq)]
#[relationship_target(relationship = LaunchedBy)]
pub struct Launched(Vec<Entity>);

#[must_use]
pub fn projectile_body(uuid: EntityUuid, launch: Launch) -> Option<impl Bundle> {
    let inside = launch
        .position
        .to_array()
        .iter()
        .all(|coordinate| (-MAX_COORDINATE..=MAX_COORDINATE).contains(coordinate));
    let flight = launch.flight;
    let bounded = flight.gravity.abs() <= Flight::MAX_SPEED
        && flight.air_drag.is_finite()
        && flight.water_drag.is_finite();
    if !inside || !bounded || !launch.velocity.is_finite() {
        return None;
    }
    let velocity = launch.velocity.clamp_length_max(Flight::MAX_SPEED);
    let body = BodyState {
        position: launch.position,
        velocity,
        ..BodyState::default()
    };
    Some((
        Body::new(body),
        Orientation::new(facing(velocity)),
        StepOutcome::default(),
        Projectile::new(flight, velocity, launch.lifetime),
        uuid,
    ))
}

type OwnerParts = (
    &'static EntityUuid,
    Has<Player>,
    Option<&'static Owner>,
    Option<&'static MotionId>,
);

pub(crate) fn show_launched(
    inserted: On<Insert<(Projectile, LaunchedBy)>>,
    mut launched: Query<(&mut Projectile, Option<&LaunchedBy>, Option<&Weightless>)>,
    owners: Query<OwnerParts>,
    mut commands: Commands,
) {
    let Ok((mut projectile, launched_by, shown)) = launched.get_mut(inserted.entity) else {
        return;
    };
    let owner = launched_by.and_then(|by| owners.get(by.0).ok());
    projectile.launched_by(owner.map(|(&key, player, ..)| Launcher { key, player }));
    let data = owner
        .and_then(|(.., owner, id)| network_id(owner, id))
        .unwrap_or_default();
    let mut entity = commands.entity(inserted.entity);
    entity.try_insert(Appearance {
        look: SpawnLook::Custom { data },
    });
    let weightless = Weightless(projectile.flight.gravity == 0.0);
    if weightless != shown.copied().unwrap_or_default() {
        entity.try_insert(weightless);
    }
}
