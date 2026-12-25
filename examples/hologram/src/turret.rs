use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query};
use bevy_ecs::{entity::Entity, lifecycle::Remove};
use glam::DVec3;
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_projectile::{
    Launch, Launched, LaunchedBy, ProjectileHitCheck, ProjectileHitClaim, Struck, projectile_body,
};
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource};
use mcrs_minecraft_entity_kind::kind::{ArmorStand, Arrow, Snowball};
use mcrs_minecraft_projectile::Flight;

use crate::hologram_plugin::Hologram;

const HAND: DVec3 = DVec3::new(0.0, 1.4, -0.5);
const THROW: DVec3 = DVec3::new(-0.3, 0.3, -0.8);
const SHOT: DVec3 = DVec3::new(0.3, 0.2, -1.2);
const LIFETIME_TICKS: u32 = 60;

/// Throws a snowball and shoots an arrow from each armor stand, which is the owner of both.
pub(crate) fn fire(
    mut commands: Commands,
    stands: Query<(Entity, &Body), (With<Hologram>, With<ArmorStand>)>,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
) {
    let mut hasher = DefaultHasher::new();
    "mcrs_minecraft_hologram_turret".hash(&mut hasher);
    let source = BirthSource::Plugin(hasher.finish());
    for (stand, body) in &stands {
        let hand = body.state().position + HAND;
        let mut uuid = || births.born(&source, sequences.next(births.tick(), &source));
        let throw = Launch {
            lifetime: LIFETIME_TICKS,
            ..Launch::new(Flight::THROWN, hand, THROW)
        };
        // The bundle is `None` for a position or a velocity that is not a finite number.
        if let Some(body) = projectile_body(uuid(), throw) {
            commands.spawn((Snowball, body, LaunchedBy(stand)));
        }
        // Nobody claims the hit of the arrow, so the vanilla plugin sticks it in the ground.
        let shot = Launch::new(Flight::ARROW, hand, SHOT);
        if let Some(body) = projectile_body(uuid(), shot) {
            commands.spawn((Arrow, body, LaunchedBy(stand)));
        }
    }
}

/// Lets each projectile of an armor stand fly through the players. The check only refuses, so do
/// nothing else here: another plugin can deny the same hit for its own reason.
pub(crate) fn spare_the_players(
    mut check: On<ProjectileHitCheck>,
    holograms: Query<(), With<Hologram>>,
    players: Query<(), With<Player>>,
) {
    let hit = check.hit();
    let own = hit
        .owner
        .and_then(|owner| owner.entity)
        .is_some_and(|owner| holograms.contains(owner));
    if own && matches!(hit.struck, Struck::Entity(target) if players.contains(target.entity)) {
        check.event_mut().deny();
    }
}

/// Claims the hit of each snowball, so no other plugin and no vanilla effect acts on it.
pub(crate) fn burst(
    mut claim: On<ProjectileHitClaim>,
    snowballs: Query<(), With<Snowball>>,
    mut commands: Commands,
) {
    let hit = *claim.hit();
    if !snowballs.contains(hit.entity) || !claim.event_mut().claim() {
        return;
    }
    match hit.struck {
        Struck::Entity(target) => {
            // The key of the owner stays in the hit after the owner has left.
            let owner = hit.owner.map(|owner| owner.key);
            bevy_log::info!("a snowball of {owner:?} hits {}", target.entity);
        }
        Struck::Block { block, .. } => {
            bevy_log::debug!("a snowball lands on {block:?} at {}", hit.point);
        }
    }
    // The projectile stops at a hit. The one who claims the hit removes it.
    commands.entity(hit.entity).despawn();
}

/// Removes the projectiles of an armor stand that somebody kills.
pub(crate) fn disarm(removed: On<Remove<ArmorStand>>, mut commands: Commands) {
    if let Ok(mut stand) = commands.get_entity(removed.entity) {
        stand.despawn_related::<Launched>();
    }
}
