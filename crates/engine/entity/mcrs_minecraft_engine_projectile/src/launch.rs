use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query};
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_engine_entity_motion_replication::{Appearance, ReportsEntries, network_id};
use mcrs_minecraft_engine_entity_motion_state::{MotionId, StepOutcome};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_projectile::{Flight, facing};
use mcrs_minecraft_replication::SpawnLook;

use crate::projectile::Projectile;

const DEFAULT_LIFETIME: u32 = 1200;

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
pub fn projectile_body(uuid: EntityUuid, launch: Launch) -> impl Bundle {
    let velocity = if launch.velocity.is_finite() {
        launch.velocity.clamp_length_max(Flight::MAX_SPEED)
    } else {
        DVec3::ZERO
    };
    let body = BodyState {
        position: launch.position,
        velocity,
        ..BodyState::default()
    };
    (
        Body::new(body),
        Orientation::new(facing(velocity)),
        StepOutcome::default(),
        Projectile::new(launch.flight, launch.lifetime),
        uuid,
    )
}

pub(crate) fn show_launched(
    inserted: On<Insert<(Projectile, LaunchedBy)>>,
    launched: Query<Option<&LaunchedBy>, With<Projectile>>,
    owners: Query<(Option<&Owner>, Option<&MotionId>)>,
    mut commands: Commands,
) {
    let Ok(launched_by) = launched.get(inserted.entity) else {
        return;
    };
    let data = launched_by
        .and_then(|by| owners.get(by.0).ok())
        .and_then(|(owner, id)| network_id(owner, id))
        .unwrap_or_default();
    commands.entity(inserted.entity).try_insert((
        Appearance {
            look: SpawnLook::Custom { data },
        },
        ReportsEntries,
    ));
}
