use core::ops::DerefMut;

use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::query::QueryData;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use bevy_ecs::system::Populated;
use bevy_ecs::system::ReadOnlySystemParam;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::StaticSystemParam;
use bevy_ecs::system::SystemParam;
use bevy_ecs::system::SystemParamItem;
use bevy_ecs::world::Mut;
use bevy_ecs::world::Ref;
use bevy_utils::Parallel;
use glam::DVec2;
use glam::DVec3;
use glam::IVec3;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::PushOutcome;
use mcrs_minecraft_body_grid::PushRules;
use mcrs_minecraft_body_grid::grid_row;
use mcrs_minecraft_body_grid::push_entity;
use mcrs_minecraft_body_grid::pushes;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_query::NoBodies;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_collision_world::block_at;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HurtTimers;
use mcrs_minecraft_engine_damage::Seat;
use mcrs_minecraft_engine_damage::{CrowdCounts, CrowdMember};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::LivingMoving;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Moving;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::TickOutcome;
use mcrs_minecraft_entity_tick::same_bits;
use mcrs_minecraft_entity_tick::tick_entity;
use mcrs_minecraft_entity_tick::turn_body;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

use crate::Body;
use crate::CrowdCandidates;
use crate::Expired;
use crate::Expiry;
use crate::ExpiryCause;
use crate::Gait;
use crate::MotionTick;
use crate::NoGravity;
use crate::Orientation;
use crate::Rest;
use crate::StirredTiles;
use crate::Travel;
use crate::crowd_candidates::CrowdList;
use crate::living_flags::{liveness, living_flags};
use crate::motion_collection::MoverQueues;
use crate::motion_row::motion_row;
use crate::pass_queue::PassQueue;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crowding {
    pub rules: PushRules,
    pub damage_type: Option<u32>,
}

pub trait BlockSource: ReadOnlySystemParam {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass);
}

pub trait BlockPass {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables);
}

const STILL_INPUT: f64 = 1.0e-7;
const VIEWER_LAG: u32 = 1;
const VIEWER_ORB_LAG: u32 = 2;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Stepped {
    entity: Entity,
    body: &'static mut Body,
    orientation: &'static mut Orientation,
    no_gravity: Ref<'static, NoGravity>,
    travel: &'static Travel,
    gait: Option<&'static mut Gait>,
    rest: &'static mut Rest,
    outcome: &'static mut StepOutcome,
    steering: Option<&'static Steering>,
    attributes: Option<Ref<'static, Attributes>>,
    id: Option<&'static MotionId>,
    timers: Option<&'static HurtTimers>,
    dying: Option<&'static Dying>,
    held: Has<MotionHold>,
}

#[derive(Default)]
pub(crate) struct StepBuffers {
    scratch: Scratch,
    actions: Vec<BlockAction>,
}

#[derive(SystemParam)]
pub(crate) struct PassParts<'w, 's> {
    stirred: Res<'w, StirredTiles>,
    grid: Res<'w, BodyGrid>,
    crowding: Res<'w, Crowding>,
    movers: ResMut<'w, MoverQueues>,
    crowds: ResMut<'w, CrowdCandidates>,
    expired: ResMut<'w, Expired>,
    buffers: Local<'s, Parallel<StepBuffers>>,
}

type ServerBodies<'w, 's> = Populated<
    'w,
    's,
    (
        Stepped,
        &'static EntityUuid,
        &'static mut Age,
        &'static EntityType,
    ),
>;
type ViewerBodies<'w, 's> = Populated<'w, 's, (Stepped, &'static ClientEntity, Ref<'static, Age>)>;

pub(crate) fn step_server_bodies<S: BlockSource>(
    source: StaticSystemParam<S>,
    clock: Res<BirthClock>,
    mut parts: PassParts,
    mut bodies: ServerBodies,
) {
    S::lend(
        &*source,
        ServerPass {
            parts: &mut parts,
            bodies: &mut bodies,
            tick: clock.0,
        },
    );
}

pub(crate) fn step_viewer_bodies<S: BlockSource>(
    source: StaticSystemParam<S>,
    tick: Res<MotionTick>,
    mut parts: PassParts,
    mut bodies: ViewerBodies,
) {
    S::lend(
        &*source,
        ViewerPass {
            parts: &mut parts,
            bodies: &mut bodies,
            tick: tick.get(),
        },
    );
}

struct ServerPass<'a, 'w, 's, 'qw, 'qs> {
    parts: &'a mut PassParts<'w, 's>,
    bodies: &'a mut ServerBodies<'qw, 'qs>,
    tick: u64,
}

impl BlockPass for ServerPass<'_, '_, '_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let side = Side::Server { authority: true };
        let (pass, buffers) = self.parts.input(blocks, tables, side, self.tick);
        let pass = &pass;
        self.bodies
            .par_iter_mut()
            .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
            .for_each_init(
                || buffers.borrow_local_mut(),
                |buffers, (stepped, key, age, &entity_type)| {
                    let StepBuffers { scratch, actions } = &mut **buffers;
                    let Some(row) = motion_row(entity_type) else {
                        return;
                    };
                    let head_yaw_limit = EntityTypeData::of(entity_type)
                        .and_then(EntityTypeData::mob)
                        .map(|mob| mob.head_yaw_limit);
                    let lifetime = match entity_type {
                        EntityType::Item => None,
                        _ => row.lifetime,
                    };
                    let body = StepBody {
                        key: *key,
                        head_yaw_limit,
                        row,
                        lifetime,
                    };
                    step(stepped, body, age, pass, scratch, actions);
                },
            );
        self.parts.recount();
    }
}

struct ViewerPass<'a, 'w, 's, 'qw, 'qs> {
    parts: &'a mut PassParts<'w, 's>,
    bodies: &'a mut ViewerBodies<'qw, 'qs>,
    tick: u64,
}

impl BlockPass for ViewerPass<'_, '_, '_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let (pass, buffers) = self.parts.input(blocks, tables, Side::Viewer, self.tick);
        let pass = &pass;
        self.bodies
            .par_iter_mut()
            .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
            .for_each_init(
                || buffers.borrow_local_mut(),
                |buffers, (stepped, client, age)| {
                    let StepBuffers { scratch, actions } = &mut **buffers;
                    let lag = if client.kind == EntityType::ExperienceOrb {
                        VIEWER_ORB_LAG
                    } else {
                        VIEWER_LAG
                    };
                    let Some(row) = motion_row(client.kind) else {
                        return;
                    };
                    let mut steps = Age::new(age.get().saturating_sub(lag));
                    let body = StepBody {
                        key: EntityUuid(client.uuid),
                        head_yaw_limit: None,
                        row,
                        lifetime: row.lifetime,
                    };
                    step(stepped, body, &mut steps, pass, scratch, actions);
                },
            );
        self.parts.recount();
    }
}

impl PassParts<'_, '_> {
    fn input<'a, W>(
        &'a self,
        world: &'a W,
        tables: &'a Tables,
        side: Side,
        tick: u64,
    ) -> (PassInput<'a, W>, &'a Parallel<StepBuffers>) {
        let Self {
            stirred,
            grid,
            crowding,
            movers,
            crowds,
            expired,
            buffers,
        } = self;
        let pass = PassInput {
            world,
            tables,
            side,
            tick,
            crowding,
            stirred,
            grid,
            movers: &movers.0,
            crowds: crowds.queues(),
            expired: &expired.queues,
        };
        (pass, &**buffers)
    }

    fn recount(&mut self) {
        self.movers.0.recount();
        self.crowds.recount();
        self.expired.queues.recount();
    }
}

struct PassInput<'a, W> {
    world: &'a W,
    tables: &'a Tables,
    side: Side,
    tick: u64,
    crowding: &'a Crowding,
    stirred: &'a StirredTiles,
    grid: &'a BodyGrid,
    movers: &'a PassQueue<Vec<Entity>>,
    crowds: &'a PassQueue<CrowdList>,
    expired: &'a PassQueue<Vec<Expiry>>,
}

impl<W> PassInput<'_, W> {
    fn moved(&self, entity: Entity) {
        self.movers.push(entity);
    }
}

struct StepBody {
    key: EntityUuid,
    head_yaw_limit: Option<f32>,
    row: MotionRow,
    lifetime: Option<u32>,
}

struct Stepping<'a> {
    entity: Entity,
    key: EntityUuid,
    head_yaw_limit: Option<f32>,
    kind: &'a MotionRow,
    lifetime: Option<u32>,
    dying: Option<&'a Dying>,
    liveness: Liveness,
    own: Option<GridRow>,
    start: BodyState,
    looked: [u32; 3],
    steering: Option<&'a Steering>,
    attributes: MotionAttributes,
    no_gravity: bool,
    travel: TravelState,
    wake: bool,
    external: bool,
}

struct Lent<'a, 'w> {
    body: &'a mut BodyState,
    orientation: &'a mut Mut<'w, Orientation>,
    gait: &'a mut GaitState,
    rest: &'a mut RestState,
    path: &'a mut MovePath,
}

fn step<W: CollisionWorld, A: DerefMut<Target = Age>>(
    stepped: SteppedItem<'_, '_>,
    StepBody {
        key,
        head_yaw_limit,
        row,
        lifetime,
    }: StepBody,
    mut age: A,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let SteppedItem {
        entity,
        body,
        mut orientation,
        no_gravity,
        travel,
        gait,
        mut rest,
        outcome,
        steering,
        attributes,
        id,
        timers,
        dying,
        held,
    } = stepped;
    let written = body.is_changed() || rest.is_changed() || no_gravity.is_changed();
    let external = written && !body.is_added();
    let Some(gait) = gait else {
        let drifting = Drifting {
            entity,
            key,
            body,
            no_gravity: no_gravity.get(),
            rest,
            kind: &row,
            lifetime,
            outcome,
            held,
            written,
            external,
        };
        return drift(drifting, &mut age, pass, scratch, actions);
    };
    let reread = attributes.as_ref().is_some_and(DetectChanges::is_changed);
    let attributes = attributes.map_or_else(MotionAttributes::default, |attributes| {
        MotionAttributes::of(attributes.instances())
    });
    let looked = rotations(orientation.state());
    let liveness = liveness(dying);
    let flags = living_flags(liveness);
    let steering = steering.filter(|_| liveness == Liveness::Alive);
    let counting =
        liveness == Liveness::Dying || timers.is_some_and(|timers| timers.state().is_counting());
    if let Some(steering) = steering {
        let wanted = steering.wanted;
        let orientation = orientation.step();
        orientation.yaw = wanted.yaw;
        orientation.pitch = wanted.pitch;
        orientation.head_yaw = wanted.head_yaw;
    }
    let steered = steering
        .is_some_and(|steering| steering.input.length_squared() >= STILL_INPUT || steering.jump);
    if steered || counting || reread {
        *rest.step() = RestState::Awake;
    }
    let start = *body.state();
    let path = outcome.path;
    let at = Stepping {
        entity,
        key,
        head_yaw_limit,
        kind: &row,
        lifetime,
        dying,
        liveness,
        own: id.map(|id| grid_row(key, &start, path, &row, attributes.scale, id.0, flags)),
        start,
        looked,
        steering,
        attributes,
        no_gravity: no_gravity.get(),
        travel: travel.state(),
        wake: written || reread || pass.stirred.wakes(TileKey::at(start.position)),
        external,
    };
    let living = Living {
        body,
        orientation,
        gait,
        rest,
        outcome,
        held,
    };
    advance(&at, living, &mut age, pass, scratch, actions);
}

struct Living<'a> {
    body: Mut<'a, Body>,
    orientation: Mut<'a, Orientation>,
    gait: Mut<'a, Gait>,
    rest: Mut<'a, Rest>,
    outcome: Mut<'a, StepOutcome>,
    held: bool,
}

fn advance<W: CollisionWorld, A: DerefMut<Target = Age>>(
    at: &Stepping<'_>,
    living: Living<'_>,
    age: &mut A,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let Living {
        mut body,
        mut orientation,
        mut gait,
        mut rest,
        mut outcome,
        held,
    } = living;
    let start = at.start;
    let mut path = outcome.path;
    let cache = SectionCache::cover(pass.world, start.position);
    let stepped = takes_step(&cache, start.position, held);
    let expiry = stepped.then(|| removed(at)).flatten();
    if let Some(expiry) = expiry {
        pass.expired.push(expiry);
    } else if stepped {
        let mut lent = Lent {
            body: body.step(),
            orientation: &mut orientation,
            gait: gait.step(),
            rest: rest.step(),
            path: &mut path,
        };
        let kernel = simulate(at, &cache, &mut lent, age, pass, scratch, actions);
        let stepped_at = Some(pass.tick);
        outcome.bypass_change_detection().stepped_at = stepped_at;
        outcome.set_if_neq(StepOutcome {
            start: start.position,
            kernel,
            path,
            stepped_at,
        });
        if let Some(expiry) = expire(at, age.get()) {
            pass.expired.push(expiry);
        }
        return;
    } else {
        if at.wake {
            *rest.step() = RestState::Awake;
        }
        if at.external || turned(at, orientation.state()) {
            pass.moved(at.entity);
        }
    }
    if at.own.is_some() {
        outcome
            .map_unchanged(|outcome| &mut outcome.path)
            .set_if_neq(MovePath::at(start.position));
    }
}

struct Drifting<'a> {
    entity: Entity,
    key: EntityUuid,
    body: Mut<'a, Body>,
    no_gravity: bool,
    rest: Mut<'a, Rest>,
    kind: &'a MotionRow,
    lifetime: Option<u32>,
    outcome: Mut<'a, StepOutcome>,
    held: bool,
    written: bool,
    external: bool,
}

fn drift<W: CollisionWorld, A: DerefMut<Target = Age>>(
    drifting: Drifting<'_>,
    age: &mut A,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let Drifting {
        entity,
        key,
        mut body,
        no_gravity,
        mut rest,
        kind,
        lifetime,
        mut outcome,
        held,
        written,
        external,
    } = drifting;
    let start = *body.state();
    let wake = written || pass.stirred.wakes(TileKey::at(start.position));
    let cache = SectionCache::cover(pass.world, start.position);
    if !takes_step(&cache, start.position, held) {
        if wake {
            *rest.step() = RestState::Awake;
        }
        if external {
            pass.moved(entity);
        }
        return;
    }
    let view = View::new(&cache, &NoBodies, pass.tables);
    let mut path = outcome.path;
    let moving = Moving {
        key,
        kind,
        body: body.step(),
        age: age.get(),
        phase: key.phase_offset(),
        last_path: &mut path,
        rest: rest.step(),
        no_gravity,
        living: None,
    };
    let kernel = tick_entity(view, pass.side, moving, wake, actions, scratch);
    actions.clear();
    age.advance();
    let stepped_at = Some(pass.tick);
    outcome.bypass_change_detection().stepped_at = stepped_at;
    outcome.set_if_neq(StepOutcome {
        start: start.position,
        kernel,
        path,
        stepped_at,
    });
    if lifetime.is_some_and(|lifetime| age.get() >= lifetime) {
        let expiry = Expiry {
            entity,
            key,
            cause: ExpiryCause::Lifetime,
        };
        pass.expired.push(expiry);
    }
    let body = *body.state();
    if same_bits(&start, &body) {
        if external {
            pass.moved(entity);
        }
        return;
    }
    let moved = external
        || body.position != start.position
        || body.flags != start.flags
        || kernel.bounced
        || wake && body.velocity != start.velocity;
    if moved {
        pass.moved(entity);
    }
}

fn simulate<W: CollisionWorld, A: DerefMut<Target = Age>>(
    at: &Stepping<'_>,
    cache: &SectionCache<'_, W>,
    lent: &mut Lent<'_, '_>,
    age: &mut A,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) -> TickOutcome {
    let crowd = at
        .own
        .and_then(|own| Some((own, push(pass, at, &own, lent, scratch)?)));
    let view = View::new(cache, pass.grid, pass.tables);
    let moving = Moving {
        key: at.key,
        kind: at.kind,
        body: lent.body,
        age: age.get(),
        phase: at.key.phase_offset(),
        last_path: lent.path,
        rest: lent.rest,
        no_gravity: at.no_gravity,
        living: Some(LivingMoving {
            steering: at.steering,
            gait: lent.gait,
            orientation: lent.orientation.state(),
            attributes: at.attributes,
            effects: MotionEffects::default(),
            travel: at.travel,
            walks_on_powder_snow: false,
            liveness: at.liveness,
        }),
    };
    let kernel = tick_entity(view, pass.side, moving, at.wake, actions, scratch);
    actions.clear();
    if let Some(head_yaw_limit) = at.head_yaw_limit {
        turn(at, lent, head_yaw_limit);
    }
    if let Some((own, crowd)) = crowd {
        let members = scratch
            .neighbours
            .iter()
            .filter(|other| other.key < own.key && pushes(&own, other))
            .map(|other| CrowdMember {
                key: other.key,
                seat: if other.flags.contains(GridFlags::IS_PASSENGER) {
                    Seat::Passenger
                } else {
                    Seat::Free
                },
            });
        let counts = CrowdCounts {
            candidates: crowd.candidates,
            free: crowd.free_candidates,
        };
        let position = lent.body.position;
        pass.crowds
            .scope(|list| list.push(at.entity, own.key, position, counts, members));
    }
    let body = *lent.body;
    let changed = !same_bits(&at.start, &body) || turned(at, lent.orientation.state());
    age.advance();
    if at.own.is_some() {
        *lent.path = MovePath {
            start: at.start.position,
            end: body.position,
        };
    }
    if at.external || changed {
        pass.moved(at.entity);
    }
    kernel
}

fn turn(at: &Stepping<'_>, lent: &mut Lent<'_, '_>, head_yaw_limit: f32) {
    let end = lent.body.position;
    let moved = DVec2::new(end.x - at.start.position.x, end.z - at.start.position.z);
    let mut orientation = *lent.orientation.state();
    let before = (turn_bits(&orientation, lent.gait), lent.gait.stable_count);
    turn_body(moved, head_yaw_limit, &mut orientation, lent.gait);
    if (turn_bits(&orientation, lent.gait), lent.gait.stable_count) == before {
        return;
    }
    *lent.orientation.step() = orientation;
    *lent.rest = RestState::Awake;
}

fn turn_bits(orientation: &OrientationState, gait: &GaitState) -> [u32; 3] {
    [
        orientation.head_yaw,
        orientation.body_yaw,
        gait.stable_head_yaw,
    ]
    .map(f32::to_bits)
}

fn push<W>(
    pass: &PassInput<'_, W>,
    at: &Stepping<'_>,
    own: &GridRow,
    lent: &mut Lent<'_, '_>,
    scratch: &mut Scratch,
) -> Option<PushOutcome> {
    let rules = &pass.crowding.rules;
    let stream = KeyedStream::new(&at.key, pass.tick);
    let velocity = &mut lent.body.velocity;
    let pushed = push_entity(pass.grid, own, rules, &stream, velocity, scratch);
    let crowded = rules.max_entity_cramming > 0
        && i64::from(pushed.candidates) > i64::from(rules.max_entity_cramming) - 1;
    if pushed.pushed || crowded {
        *lent.rest = RestState::Awake;
    }
    let alive = at.liveness == Liveness::Alive;
    (pushed.crowd_damage && pass.crowding.damage_type.is_some() && alive).then_some(pushed)
}

fn removed(at: &Stepping<'_>) -> Option<Expiry> {
    let died = at.dying.is_some_and(|dying| dying.state().corpse_removed());
    died.then_some(Expiry {
        entity: at.entity,
        key: at.key,
        cause: ExpiryCause::Death,
    })
}

fn expire(at: &Stepping<'_>, age: u32) -> Option<Expiry> {
    let expires = at.lifetime.is_some_and(|lifetime| age >= lifetime);
    expires.then_some(Expiry {
        entity: at.entity,
        key: at.key,
        cause: ExpiryCause::Lifetime,
    })
}

fn turned(at: &Stepping<'_>, orientation: &OrientationState) -> bool {
    rotations(orientation) != at.looked
}

fn rotations(orientation: &OrientationState) -> [u32; 3] {
    [orientation.yaw, orientation.pitch, orientation.head_yaw].map(f32::to_bits)
}

pub fn takes_step<W: CollisionWorld>(world: &W, position: DVec3, held: bool) -> bool {
    !held
        && !matches!(
            world.section(SectionPos::from(block_at(position))),
            SectionLookup::Unloaded
        )
}

const WINDOW_SECTIONS: usize = 8;

pub(crate) struct SectionCache<'a, W: CollisionWorld + 'a> {
    base: &'a W,
    low: IVec3,
    high: IVec3,
    sections: [SectionLookup<W::Section<'a>>; WINDOW_SECTIONS],
}

pub(crate) enum CachedSection<'s, S> {
    Cache(&'s S),
    Base(S),
}

impl<'a, W: CollisionWorld> SectionCache<'a, W> {
    pub(crate) fn cover(base: &'a W, position: DVec3) -> Self {
        let low = SectionPos::from(position - DVec3::new(2.0, 4.0, 2.0)).0;
        let high = SectionPos::from(position + DVec3::new(2.0, 4.0, 2.0))
            .0
            .min(low.saturating_add(IVec3::ONE));
        let mut cache = Self {
            base,
            low,
            high,
            sections: [const { SectionLookup::Unloaded }; WINDOW_SECTIONS],
        };
        for y in low.y..=high.y {
            for z in low.z..=high.z {
                for x in low.x..=high.x {
                    let at = IVec3::new(x, y, z);
                    let Some(index) = cache.index(at) else {
                        continue;
                    };
                    if let Some(slot) = cache.sections.get_mut(index) {
                        *slot = base.section(SectionPos(at));
                    }
                }
            }
        }
        cache
    }

    fn index(&self, at: IVec3) -> Option<usize> {
        if !(at.cmpge(self.low).all() && at.cmple(self.high).all()) {
            return None;
        }
        let offset = (at - self.low).as_uvec3();
        usize::try_from(offset.x + 2 * offset.z + 4 * offset.y).ok()
    }
}

impl<'a, W: CollisionWorld> CollisionWorld for SectionCache<'a, W> {
    type Section<'s>
        = CachedSection<'s, W::Section<'a>>
    where
        Self: 's;

    fn section(&self, at: SectionPos) -> SectionLookup<Self::Section<'_>> {
        let cached = self.index(at.0).and_then(|index| self.sections.get(index));
        match cached {
            Some(SectionLookup::Loaded(section)) => {
                SectionLookup::Loaded(CachedSection::Cache(section))
            }
            Some(SectionLookup::Outside) => SectionLookup::Outside,
            Some(SectionLookup::Unloaded) => SectionLookup::Unloaded,
            None => match self.base.section(at) {
                SectionLookup::Loaded(section) => {
                    SectionLookup::Loaded(CachedSection::Base(section))
                }
                SectionLookup::Outside => SectionLookup::Outside,
                SectionLookup::Unloaded => SectionLookup::Unloaded,
            },
        }
    }

    fn border(&self) -> Option<&WorldBorder> {
        self.base.border()
    }
}

impl<S: CollisionSection> CollisionSection for CachedSection<'_, S> {
    fn masks(&self) -> Option<&SectionMasks> {
        match self {
            Self::Cache(section) => section.masks(),
            Self::Base(section) => section.masks(),
        }
    }

    fn state(&self, at: LocalPos) -> BlockStateId {
        match self {
            Self::Cache(section) => section.state(at),
            Self::Base(section) => section.state(at),
        }
    }
}
