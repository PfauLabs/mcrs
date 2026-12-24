use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{Has, QueryData, With, Without};
use bevy_ecs::system::{If, Query, Res, Single, SystemParam};
use glam::DVec3;
use mcrs_minecraft_block::body_in_water;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::{GridFlags, GridRow};
use mcrs_minecraft_collision_shape::{Aabb, Axis, CollisionTable};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::{
    BlockHit, CollisionWorld, PathStop, path_stop, sight_clear, sign,
};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_damage::{Dying, HitTarget};
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_state::{MotionHold, StepOutcome};
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_tick::{MovePath, TickOutcome};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::{Age, BodyState};
use mcrs_minecraft_projectile::{
    MAX_MARGIN, Medium, ProjectileFamily, body_hit, hit_margin, turned,
};
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_volume::BlockVolume;

use crate::hit::{HitState, ProjectileHit, Struck};
use crate::launch::LaunchedBy;
use crate::projectile::{Progress, Projectile};
use crate::settle::{Flown, FoundHit};

const BATCHES_PER_THREAD: usize = 4;
const BACK_FROM_BLOCK: f64 = 0.05_f32 as f64;
const OWNER_CLEARANCE: f64 = 1.0;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Flying {
    entity: Entity,
    key: &'static EntityUuid,
    size: &'static EntitySize,
    projectile: &'static mut Projectile,
    body: &'static mut Body,
    orientation: &'static mut Orientation,
    age: &'static mut Age,
    outcome: &'static mut StepOutcome,
    launched_by: Option<&'static LaunchedBy>,
}

#[derive(SystemParam)]
pub(crate) struct Bodies<'w, 's> {
    grid: Res<'w, BodyGrid>,
    ids: Option<Res<'w, NetworkIds>>,
    rules: Option<Res<'w, GameRules>>,
    owners: Query<'w, 's, (&'static EntityUuid, Has<Player>)>,
    dying: Query<'w, 's, (), With<Dying>>,
}

#[derive(Clone, Copy)]
struct Launcher {
    entity: Entity,
    key: EntityUuid,
    player: bool,
}

#[derive(Clone, Copy)]
struct Candidate {
    target: HitTarget,
    point: DVec3,
    distance: f64,
}

pub(crate) fn fly(
    world: WorldView,
    dimension: Single<Entity, With<Dimension>>,
    tables: If<Res<PhysicsTables>>,
    blocks: Option<Res<Blocks>>,
    bodies: Bodies,
    flown: Res<Flown>,
    mut projectiles: Query<Flying, Without<MotionHold>>,
) {
    let Some(view) = world.get(*dimension) else {
        return;
    };
    let table = tables.collision();
    let solid = BlockWorld {
        blocks: &view,
        table,
    };
    let in_water = |bounds: &Aabb| {
        blocks.as_deref().is_some_and(|blocks| {
            body_in_water(blocks, bounds.min, bounds.max, |pos| view.block(pos).ok())
        })
    };
    let flown = &*flown;
    projectiles
        .par_iter_mut()
        .batching_strategy(BatchingStrategy::new().batches_per_thread(BATCHES_PER_THREAD))
        .for_each(|flying| {
            let entity = flying.entity;
            match flying.step(&solid, table, &bodies, in_water) {
                Flew::Rested => {}
                Flew::Expired => flown.expired.scope(|list| list.push(entity)),
                Flew::Moved(hit) => {
                    flown.moved.scope(|list| list.push(entity));
                    if let Some(hit) = hit {
                        flown.found.scope(|list| list.push(hit));
                    }
                }
            }
        });
}

enum Flew {
    Rested,
    Expired,
    Moved(Option<FoundHit>),
}

impl FlyingItem<'_, '_> {
    fn step<W: CollisionWorld>(
        mut self,
        world: &W,
        table: &CollisionTable,
        bodies: &Bodies<'_, '_>,
        in_water: impl Fn(&Aabb) -> bool,
    ) -> Flew {
        self.age.advance();
        let projectile = &mut *self.projectile;
        projectile.ticks_left = projectile.ticks_left.saturating_sub(1);
        if projectile.ticks_left == 0 {
            return Flew::Expired;
        }
        let before = *self.body.state();
        let from = before.position;
        if projectile.is_stopped() {
            return Flew::Rested;
        }
        let launcher = self.launched_by.and_then(|by| bodies.launcher(by.0));
        let medium = if projectile.in_water {
            Medium::Water
        } else {
            Medium::Air
        };
        let family = projectile.flight.family;
        let step = projectile.flight.step(before.velocity, medium);
        let to = from + step.displacement;
        let stop = path_stop(world, table, from, to);
        if stop == Some(PathStop::Unloaded(from)) {
            return Flew::Rested;
        }
        let bounds = |at| Aabb::of_body(at, self.size.width, self.size.height);
        if family == ProjectileFamily::Arrow && !projectile.left_owner {
            projectile.left_owner = bodies.is_clear_of(launcher, bounds(from), before.velocity);
        }
        let end = match stop {
            None => to,
            Some(PathStop::Block(hit)) => hit.point,
            Some(PathStop::Unloaded(point)) => point,
        };
        let shot = Shot {
            family,
            from,
            displacement: end - from,
            margin: hit_margin(self.age.get()),
            safe_owner: launcher.filter(|_| !projectile.left_owner),
            by_player: launcher.is_some_and(|launcher| launcher.player),
            last_struck: projectile.last_struck,
        };
        let candidate = bodies.first_struck(&shot, |a, b| sight_clear(world, table, a, b));
        let (position, velocity, struck) = match (candidate, stop) {
            (Some(Candidate { target, point, .. }), _) => {
                (point, DVec3::ZERO, Some((Struck::Entity(target), point)))
            }
            (None, Some(PathStop::Block(hit))) => (
                hit.point - signs(step.at_hit) * BACK_FROM_BLOCK,
                DVec3::ZERO,
                Some((struck_block(&hit, step.displacement), hit.point)),
            ),
            (None, Some(PathStop::Unloaded(point))) => (point, before.velocity, None),
            (None, None) => (to, step.after, None),
        };
        if family == ProjectileFamily::Thrown && !projectile.left_owner {
            projectile.left_owner = bodies.is_clear_of(launcher, bounds(position), velocity);
        }
        projectile.in_water = in_water(&bounds(position));
        if let Some((Struck::Entity(target), _)) = struck {
            projectile.last_struck = Some(target.key);
        }
        let bounced = struck.is_some() || projectile.progress == Progress::Resumed;
        projectile.progress = if struck.is_some() {
            Progress::Stopped
        } else {
            Progress::Flying
        };
        let next = turned(self.orientation.state(), step.at_hit);
        *self.orientation.step() = next;
        *self.body.step() = BodyState {
            position,
            velocity,
            ..before
        };
        *self.outcome = StepOutcome {
            start: from,
            kernel: TickOutcome {
                bounced,
                ..TickOutcome::default()
            },
            path: MovePath {
                start: from,
                end: position,
            },
        };
        Flew::Moved(struck.map(|(struck, point)| FoundHit {
            key: *self.key,
            hit: ProjectileHit {
                entity: self.entity,
                owner: launcher.map(|launcher| launcher.entity),
                struck,
                point,
                velocity: step.at_hit,
                state: HitState::Open,
            },
        }))
    }
}

struct Shot {
    family: ProjectileFamily,
    from: DVec3,
    displacement: DVec3,
    margin: f64,
    safe_owner: Option<Launcher>,
    by_player: bool,
    last_struck: Option<EntityUuid>,
}

impl Bodies<'_, '_> {
    fn launcher(&self, entity: Entity) -> Option<Launcher> {
        let (&key, player) = self.owners.get(entity).ok()?;
        Some(Launcher {
            entity,
            key,
            player,
        })
    }

    fn is_clear_of(&self, launcher: Option<Launcher>, bounds: Aabb, velocity: DVec3) -> bool {
        let Some(launcher) = launcher else {
            return true;
        };
        let near = bounds
            .expand_towards(velocity)
            .inflate(DVec3::splat(OWNER_CLEARANCE));
        let mut clear = true;
        self.grid
            .rows_in(near, |row| clear &= row.key != launcher.key);
        clear
    }

    fn first_struck(&self, shot: &Shot, clear: impl Fn(DVec3, DVec3) -> bool) -> Option<Candidate> {
        let start = Aabb::new(shot.from, shot.from);
        let path = start
            .expand_towards(shot.displacement)
            .inflate(DVec3::splat(f64::from(MAX_MARGIN)));
        let mut first: Option<Candidate> = None;
        self.grid.rows_in(path, |row| {
            let Some(candidate) = self.candidate(shot, row, &clear) else {
                return;
            };
            let nearer = first.is_none_or(|first| {
                (candidate.distance, candidate.target.key) < (first.distance, first.target.key)
            });
            if nearer {
                first = Some(candidate);
            }
        });
        first
    }

    fn candidate(
        &self,
        shot: &Shot,
        row: &GridRow,
        clear: impl Fn(DVec3, DVec3) -> bool,
    ) -> Option<Candidate> {
        let player = row.flags.contains(GridFlags::PLAYER);
        if row.flags.contains(GridFlags::SPECTATOR)
            || shot.last_struck == Some(row.key)
            || shot.safe_owner.is_some_and(|owner| owner.key == row.key)
            || (player && shot.by_player && !self.allows_pvp())
        {
            return None;
        }
        let point = body_hit(
            shot.family,
            shot.from,
            shot.displacement,
            &row.bounds(),
            shot.margin,
            clear,
        )?;
        let entity = self.ids.as_deref()?.get(wire_id(row.id).0)?;
        if self.dying.contains(entity) {
            return None;
        }
        let measured = match shot.family {
            ProjectileFamily::Arrow => row.position,
            ProjectileFamily::Thrown => point,
        };
        Some(Candidate {
            target: HitTarget {
                entity,
                key: row.key,
                position: row.position,
            },
            point,
            distance: shot.from.distance_squared(measured),
        })
    }

    fn allows_pvp(&self) -> bool {
        self.rules
            .as_deref()
            .is_none_or(|rules| rules.is_on(GameRule::Pvp))
    }
}

fn signs(velocity: DVec3) -> DVec3 {
    DVec3::from(velocity.to_array().map(|value| f64::from(sign(value))))
}

fn struck_block(hit: &BlockHit, displacement: DVec3) -> Struck {
    let face = hit.axis.map(|axis| {
        let backward = axis.of(displacement) < 0.0;
        match (axis, backward) {
            (Axis::X, true) => Direction::East,
            (Axis::X, false) => Direction::West,
            (Axis::Y, true) => Direction::Up,
            (Axis::Y, false) => Direction::Down,
            (Axis::Z, true) => Direction::South,
            (Axis::Z, false) => Direction::North,
        }
    });
    Struck::Block {
        block: hit.block,
        face,
    }
}
