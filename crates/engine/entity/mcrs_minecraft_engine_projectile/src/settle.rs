use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query, Res, ResMut};
use bevy_ecs::world::World;
use bevy_utils::Parallel;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::hit::{ProjectileHit, ProjectileHitCheck, Struck};
use crate::projectile::Projectile;

#[derive(Resource, Default)]
pub(crate) struct Flown {
    pub(crate) moved: Parallel<Vec<Entity>>,
    pub(crate) expired: Parallel<Vec<Entity>>,
    pub(crate) found: Parallel<Vec<FoundHit>>,
    pub(crate) hits: Vec<FoundHit>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FoundHit {
    pub(crate) key: EntityUuid,
    pub(crate) hit: ProjectileHit,
}

pub(crate) fn settle_flight(
    mut flown: ResMut<Flown>,
    mut movers: ResMut<Movers>,
    mut commands: Commands,
) {
    let Flown {
        moved,
        found,
        expired,
        hits,
    } = &mut *flown;
    movers.extend(moved.iter_mut().flat_map(|list| list.drain(..)));
    for entity in expired.iter_mut().flat_map(|list| list.drain(..)) {
        commands.entity(entity).try_despawn();
    }
    hits.extend(found.iter_mut().flat_map(|list| list.drain(..)));
    hits.sort_unstable_by_key(|found| found.key);
    for FoundHit { hit, .. } in hits.drain(..) {
        commands.queue(move |world: &mut World| report_hit(world, hit));
    }
}

pub(crate) fn hold_velocities(
    movers: Res<Movers>,
    mut projectiles: Query<(&Projectile, &mut Body)>,
) {
    for &entity in movers.entities() {
        let Ok((projectile, mut body)) = projectiles.get_mut(entity) else {
            continue;
        };
        let velocity = body.state().velocity;
        let shown = projectile.velocity_to_show(velocity);
        if shown != velocity {
            body.step().velocity = shown;
        }
    }
}

fn report_hit(world: &mut World, hit: ProjectileHit) {
    if world.get_entity(hit.entity).is_err() {
        return;
    }
    if let Struck::Entity(target) = hit.struck
        && world.get_entity(target.entity).is_err()
    {
        if let Some(mut projectile) = world.get_mut::<Projectile>(hit.entity) {
            projectile.resume(hit.velocity);
        }
        return;
    }
    let mut check = ProjectileHitCheck::new(hit);
    world.trigger_ref(&mut check);
    world.flush();
    if world.get_entity(hit.entity).is_ok() {
        world.trigger(*check.hit());
    }
}
