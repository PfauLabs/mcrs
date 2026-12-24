use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{If, Query, Res, Single, SystemParam};
use glam::DVec3;
use mcrs_minecraft_block::body_in_water;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::{GridFlags, GridRow};
use mcrs_minecraft_collision_shape::{Aabb, CollisionTable};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_collision_world::{
    BlockHit, CollisionWorld, PathStop, path_stop, sight_clear, sign,
};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_damage::{Dying, HitTarget};
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_state::{MotionHold, StepOutcome};
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_projectile::{MAX_MARGIN, ProjectileFamily, body_hit, hit_margin, turned};
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_volume::BlockVolume;
use smallvec::SmallVec;

use crate::hit::{ProjectileOwner, Struck};
use crate::launch::LaunchedBy;
use crate::projectile::{Landing, Launcher, Progress, Projectile};
use crate::settle::{Flown, FoundHit, Stop};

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
    dying: Query<'w, 's, (), With<Dying>>,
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
        .for_each(|flying| flying.fly(&solid, table, &bodies, in_water, flown));
}

struct Course {
    stops: SmallVec<[Stop; 2]>,
    at_hit: DVec3,
    turns: bool,
    redirected: bool,
}

impl FlyingItem<'_, '_> {
    fn fly<W: CollisionWorld>(
        mut self,
        world: &W,
        table: &CollisionTable,
        bodies: &Bodies<'_, '_>,
        in_water: impl Fn(&Aabb) -> bool,
        flown: &Flown,
    ) {
        self.age.advance();
        let flights_left = self.projectile.ticks_left;
        if flights_left > 0 {
            self.projectile.ticks_left = flights_left.saturating_sub(1);
            if let Some(course) = self.course(world, table, bodies, in_water) {
                self.take(course, flown);
            }
        }
        if flights_left <= 1 {
            flown.spent.scope(|list| list.push(self.entity));
        }
    }

    fn course<W: CollisionWorld>(
        &self,
        world: &W,
        table: &CollisionTable,
        bodies: &Bodies<'_, '_>,
        in_water: impl Fn(&Aabb) -> bool,
    ) -> Option<Course> {
        let projectile = &*self.projectile;
        let body = self.body.state();
        let from = body.position;
        let velocity = projectile.velocity_to_fly(body.velocity)?;
        let redirected = projectile.progress != Progress::Flying || velocity != projectile.velocity;
        let step = projectile.flight.step(velocity, projectile.medium());
        let family = projectile.flight.family;
        if family == ProjectileFamily::Arrow
            && let Some(PathStop::Block(hit)) = path_stop(world, table, from, from)
        {
            let landing = Landing {
                position: from,
                velocity: DVec3::ZERO,
                in_water: projectile.in_water,
                left_owner: projectile.left_owner,
            };
            let stop = Stop {
                struck: Some(struck_block(&hit, step.displacement)),
                point: from,
                landing,
            };
            return Some(Course {
                stops: [stop].into_iter().collect(),
                at_hit: step.at_hit,
                turns: false,
                redirected,
            });
        }
        let to = from + step.displacement;
        let stop = path_stop(world, table, from, to);
        if stop == Some(PathStop::Unloaded(from)) {
            return None;
        }
        let bounds = |at| Aabb::of_body(at, self.size.width, self.size.height);
        let launcher = projectile.launcher;
        let left_owner = projectile.left_owner
            || (family == ProjectileFamily::Arrow
                && bodies.is_clear_of(launcher, bounds(from), step.at_hit));
        let land = |position, velocity| Landing {
            position,
            velocity,
            in_water: in_water(&bounds(position)),
            left_owner: left_owner
                || (family == ProjectileFamily::Thrown
                    && bodies.is_clear_of(launcher, bounds(position), velocity)),
        };
        let end = match stop {
            None => Stop {
                struck: None,
                point: to,
                landing: land(to, step.after),
            },
            Some(PathStop::Unloaded(point)) => Stop {
                struck: None,
                point,
                landing: land(point, velocity),
            },
            Some(PathStop::Block(hit)) => {
                let back = match family {
                    ProjectileFamily::Arrow => signs(step.at_hit) * BACK_FROM_BLOCK,
                    ProjectileFamily::Thrown => DVec3::ZERO,
                };
                Stop {
                    struck: Some(struck_block(&hit, step.displacement)),
                    point: hit.point,
                    landing: land(hit.point - back, DVec3::ZERO),
                }
            }
        };
        let shot = Shot {
            family,
            from,
            displacement: end.point - from,
            margin: hit_margin(self.age.get()),
            safe_owner: launcher
                .filter(|_| !left_owner)
                .map(|launcher| launcher.key),
            by_player: launcher.is_some_and(|launcher| launcher.player),
            struck: &projectile.struck,
        };
        let struck = bodies.struck(&shot, |a, b| sight_clear(world, table, a, b));
        let stops = struck
            .into_iter()
            .map(|Candidate { target, point, .. }| Stop {
                struck: Some(Struck::Entity(target)),
                point,
                landing: land(point, DVec3::ZERO),
            });
        Some(Course {
            stops: stops.chain([end]).collect(),
            at_hit: step.at_hit,
            turns: true,
            redirected,
        })
    }

    fn take(&mut self, course: Course, flown: &Flown) {
        let Some(&first) = course.stops.first() else {
            return;
        };
        self.projectile.land(first.landing, first.progress());
        if course.turns {
            let next = turned(self.orientation.state(), course.at_hit);
            *self.orientation.step() = next;
        }
        let body = self.body.step();
        body.position = first.landing.position;
        body.velocity = first.landing.velocity;
        self.outcome
            .reborrow()
            .map_unchanged(|outcome| &mut outcome.kernel.bounced)
            .set_if_neq(first.struck.is_some() || course.redirected);
        flown.moved.scope(|list| list.push(self.entity));
        if first.struck.is_none() {
            return;
        }
        let owner = self.projectile.launcher.map(|launcher| ProjectileOwner {
            entity: self.launched_by.map(|by| by.0),
            key: launcher.key,
            player: launcher.player,
        });
        let hit = FoundHit {
            entity: self.entity,
            key: *self.key,
            owner,
            velocity: course.at_hit,
            stops: course.stops,
        };
        flown.found.scope(|list| list.push(hit));
    }
}

struct Shot<'a> {
    family: ProjectileFamily,
    from: DVec3,
    displacement: DVec3,
    margin: f64,
    safe_owner: Option<EntityUuid>,
    by_player: bool,
    struck: &'a [EntityUuid],
}

impl Bodies<'_, '_> {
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

    fn struck(
        &self,
        shot: &Shot<'_>,
        clear: impl Fn(DVec3, DVec3) -> bool,
    ) -> SmallVec<[Candidate; 2]> {
        let start = Aabb::new(shot.from, shot.from);
        let path = start
            .expand_towards(shot.displacement)
            .inflate(DVec3::splat(f64::from(MAX_MARGIN)));
        let mut struck = SmallVec::new();
        self.grid.rows_in(path, |row| {
            struck.extend(self.candidate(shot, row, &clear));
        });
        struck.sort_unstable_by(|left: &Candidate, right| {
            left.distance
                .total_cmp(&right.distance)
                .then(left.target.key.cmp(&right.target.key))
        });
        struck
    }

    fn candidate(
        &self,
        shot: &Shot<'_>,
        row: &GridRow,
        clear: impl Fn(DVec3, DVec3) -> bool,
    ) -> Option<Candidate> {
        let player = row.flags.contains(GridFlags::PLAYER);
        if row.flags.contains(GridFlags::SPECTATOR)
            || shot.struck.contains(&row.key)
            || shot.safe_owner == Some(row.key)
            || (shot.family == ProjectileFamily::Arrow
                && player
                && shot.by_player
                && !self.allows_pvp())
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
    Struck::Block {
        block: hit.block,
        face: hit
            .axis
            .map(|axis| Direction::facing_against(displacement, axis.index())),
    }
}
