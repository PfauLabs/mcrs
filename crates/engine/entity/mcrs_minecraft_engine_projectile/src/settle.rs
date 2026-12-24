use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query, Res, ResMut};
use bevy_ecs::world::World;
use bevy_utils::Parallel;
use glam::DVec3;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_entity_key::EntityUuid;
use smallvec::SmallVec;

use crate::hit::{
    HitState, ProjectileHit, ProjectileHitCheck, ProjectileHitClaim, ProjectileOwner, Struck,
};
use crate::projectile::{Landing, Progress, Projectile};

#[derive(Resource, Default)]
pub(crate) struct Flown {
    pub(crate) moved: Parallel<Vec<Entity>>,
    pub(crate) spent: Parallel<Vec<Entity>>,
    pub(crate) found: Parallel<Vec<FoundHit>>,
    pub(crate) hits: Vec<FoundHit>,
}

#[derive(Clone, Debug)]
pub(crate) struct FoundHit {
    pub(crate) entity: Entity,
    pub(crate) key: EntityUuid,
    pub(crate) owner: Option<ProjectileOwner>,
    pub(crate) velocity: DVec3,
    pub(crate) stops: SmallVec<[Stop; 2]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stop {
    pub(crate) struck: Option<Struck>,
    pub(crate) point: DVec3,
    pub(crate) landing: Landing,
}

impl Stop {
    pub(crate) const fn progress(&self) -> Progress {
        if self.struck.is_some() {
            Progress::Stopped
        } else {
            Progress::Flying
        }
    }
}

pub(crate) fn settle_flight(
    mut flown: ResMut<Flown>,
    mut movers: ResMut<Movers>,
    mut commands: Commands,
) {
    let Flown {
        moved,
        found,
        spent,
        hits,
    } = &mut *flown;
    movers.extend(moved.iter_mut().flat_map(|list| list.drain(..)));
    hits.extend(found.iter_mut().flat_map(|list| list.drain(..)));
    hits.sort_unstable_by_key(|found| found.key);
    for found in hits.drain(..) {
        commands.queue(move |world: &mut World| report_hit(world, &found));
    }
    for entity in spent.iter_mut().flat_map(|list| list.drain(..)) {
        commands.queue(move |world: &mut World| remove_spent(world, entity));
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

fn report_hit(world: &mut World, found: &FoundHit) {
    let mut here = true;
    for stop in &found.stops {
        if !here && !move_on(world, found.entity, stop) {
            return;
        }
        here = false;
        let Some(struck) = stop.struck else {
            return;
        };
        let hit = ProjectileHit {
            entity: found.entity,
            owner: found.owner,
            struck,
            point: stop.point,
            velocity: found.velocity,
            state: HitState::Open,
        };
        if let Struck::Entity(target) = struck
            && !strikes(world, &hit, target)
        {
            continue;
        }
        let mut claim = ProjectileHitClaim::new(hit);
        world.trigger_ref(&mut claim);
        world.flush();
        if world.get_entity(found.entity).is_ok() {
            world.trigger(*claim.hit());
        }
        return;
    }
}

fn strikes(world: &mut World, hit: &ProjectileHit, target: HitTarget) -> bool {
    if world.get_entity(target.entity).is_err() {
        return false;
    }
    if let Some(mut projectile) = world.get_mut::<Projectile>(hit.entity) {
        projectile.struck.push(target.key);
    }
    let mut check = ProjectileHitCheck::new(*hit);
    world.trigger_ref(&mut check);
    world.flush();
    !check.is_denied()
}

fn move_on(world: &mut World, entity: Entity, stop: &Stop) -> bool {
    let Ok(mut flying) = world.get_entity_mut(entity) else {
        return false;
    };
    if let Some(mut projectile) = flying.get_mut::<Projectile>() {
        projectile.land(stop.landing, stop.progress());
    }
    if let Some(mut body) = flying.get_mut::<Body>() {
        let body = body.step();
        body.position = stop.landing.position;
        body.velocity = stop.landing.velocity;
    }
    true
}

fn remove_spent(world: &mut World, entity: Entity) {
    if world
        .get::<Projectile>(entity)
        .is_some_and(|projectile| projectile.ticks_left == 0)
    {
        world.despawn(entity);
    }
}
