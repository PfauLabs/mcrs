use core::ops::DerefMut;

use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Discard;
use bevy_ecs::observer::On;
use bevy_ecs::query::Has;
use bevy_ecs::query::QueryData;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use bevy_ecs::system::ParallelCommands;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::StaticSystemParam;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::Mut;
use bevy_ecs::world::Ref;
use bevy_utils::Parallel;
use glam::DVec2;
use glam::DVec3;
use glam::IVec3;
use mcrs_minecraft_collision_query::NoEntities;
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
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::Climbing;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::FAST_LAVA_CURRENT;
use mcrs_minecraft_entity_tick::LAVA_CURRENT;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::LivingMoving;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Moving;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::TickOutcome;
use mcrs_minecraft_entity_tick::fluid_contact;
use mcrs_minecraft_entity_tick::same_bits;
use mcrs_minecraft_entity_tick::tick_entity;
use mcrs_minecraft_entity_tick::turn_body;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::ClientEntity;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::ClimbRule;
use mcrs_minecraft_motion_state::FluidContact;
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

use crate::BlockPass;
use crate::BlockSource;
use crate::Expired;
use crate::Expiry;
use crate::ExpiryCause;
use crate::Gait;
use crate::NoGravity;
use crate::Rest;
use crate::StirredTiles;
use crate::entity_motion::KinematicsMut;
use crate::entity_motion::KinematicsMutItem;
use crate::living_flags::liveness;
use crate::motion_collection::MoverQueues;
use crate::motion_row::motion_row;
use crate::pass_queue::PassQueue;
use crate::push_entities::Shoved;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct LavaCurrent(pub f64);

impl LavaCurrent {
    pub const FAST: Self = Self(FAST_LAVA_CURRENT);
}

impl Default for LavaCurrent {
    fn default() -> Self {
        Self(LAVA_CURRENT)
    }
}

const VIEWER_LAG: u32 = 1;

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Drifter {
    entity: Entity,
    kinematics: KinematicsMut,
    no_gravity: Ref<'static, NoGravity>,
    rest: &'static mut Rest,
    outcome: &'static mut StepOutcome,
    held: Has<MotionHold>,
}

impl DrifterItem<'_, '_> {
    fn written(&self) -> bool {
        self.kinematics.is_changed() || self.rest.is_changed() || self.no_gravity.is_changed()
    }

    fn external(&self) -> bool {
        self.written() && !self.kinematics.is_added()
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Stepped {
    drifter: Drifter,
    living: Option<(
        &'static mut Gait,
        &'static mut BodyRotation,
        &'static mut Shoved,
    )>,
    no_ai: Option<&'static NoAi>,
    steering: Option<&'static Steering>,
    attributes: Option<Ref<'static, Attributes>>,
    id: Option<&'static MotionId>,
    timers: Option<&'static HurtTimers>,
    dying: Option<&'static Dying>,
}

#[derive(Default)]
pub(crate) struct StepBuffers {
    scratch: Scratch,
    actions: Vec<BlockAction>,
}

#[derive(SystemParam)]
pub(crate) struct DriftParts<'w, 's> {
    stirred: Res<'w, StirredTiles>,
    lava_current: Res<'w, LavaCurrent>,
    movers: ResMut<'w, MoverQueues>,
    expired: ResMut<'w, Expired>,
    buffers: Local<'s, Parallel<StepBuffers>>,
    commands: ParallelCommands<'w, 's>,
}

type ServerEntities<'w, 's> = Populated<
    'w,
    's,
    (
        Stepped,
        &'static EntityUuid,
        &'static mut Age,
        &'static EntityType,
    ),
>;
type ViewerEntities<'w, 's> =
    Populated<'w, 's, (Drifter, &'static ClientEntity, Ref<'static, Age>)>;

type WadingPlayers<'w, 's> =
    Populated<'w, 's, (&'static Transform, PlayerShape, &'static mut FluidContact), With<Player>>;

pub(crate) fn sense_player_fluids<S: BlockSource>(
    source: StaticSystemParam<S>,
    mut players: WadingPlayers,
) {
    S::lend(
        &*source,
        PlayerFluidPass {
            players: &mut players,
        },
    );
}

struct PlayerFluidPass<'a, 'w, 's> {
    players: &'a mut WadingPlayers<'w, 's>,
}

impl BlockPass for PlayerFluidPass<'_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let view = View::new(blocks, &NoEntities, tables);
        for (transform, shape, mut contact) in self.players.iter_mut() {
            contact.set_if_neq(fluid_contact(
                view,
                transform.translation,
                shape.dimensions(),
            ));
        }
    }
}

pub(crate) fn step_server_entities<S: BlockSource>(
    source: StaticSystemParam<S>,
    mut parts: DriftParts,
    mut entities: ServerEntities,
) {
    S::lend(
        &*source,
        ServerPass {
            parts: &mut parts,
            entities: &mut entities,
        },
    );
}

pub(crate) fn step_viewer_entities<S: BlockSource>(
    source: StaticSystemParam<S>,
    mut parts: DriftParts,
    mut entities: ViewerEntities,
) {
    S::lend(
        &*source,
        ViewerPass {
            parts: &mut parts,
            entities: &mut entities,
        },
    );
}

struct ServerPass<'a, 'w, 's, 'qw, 'qs> {
    parts: &'a mut DriftParts<'w, 's>,
    entities: &'a mut ServerEntities<'qw, 'qs>,
}

impl BlockPass for ServerPass<'_, '_, '_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let side = Side::Server { authority: true };
        let (pass, buffers) = self.parts.input(blocks, tables, side);
        let pass = &pass;
        self.entities
            .par_iter_mut()
            .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
            .for_each_init(
                || buffers.borrow_local_mut(),
                |buffers, (stepped, key, age, &entity_type)| {
                    let StepBuffers { scratch, actions } = &mut **buffers;
                    let Some(row) = motion_row(entity_type) else {
                        if stepped.drifter.external() {
                            pass.moved(stepped.drifter.entity);
                        }
                        return;
                    };
                    let subject = StepSubject { key: *key, row };
                    step(stepped, subject, age, pass, scratch, actions);
                },
            );
        self.parts.recount();
    }
}

struct ViewerPass<'a, 'w, 's, 'qw, 'qs> {
    parts: &'a mut DriftParts<'w, 's>,
    entities: &'a mut ViewerEntities<'qw, 'qs>,
}

impl BlockPass for ViewerPass<'_, '_, '_, '_, '_> {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables) {
        let (pass, buffers) = self.parts.input(blocks, tables, Side::Viewer);
        let pass = &pass;
        self.entities
            .par_iter_mut()
            .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
            .for_each_init(
                || buffers.borrow_local_mut(),
                |buffers, (mut drifter, client, age)| {
                    let StepBuffers { scratch, actions } = &mut **buffers;
                    let Some(row) = motion_row(client.kind) else {
                        return;
                    };
                    let first_orb_tick = client.kind == EntityType::ExperienceOrb && age.get() == 1;
                    drifter.held = !ticked(&age) || first_orb_tick;
                    let mut steps = Age::new(age.get().saturating_sub(VIEWER_LAG));
                    let subject = StepSubject {
                        key: EntityUuid(client.uuid),
                        row,
                    };
                    drift(drifter, &subject, &mut steps, pass, scratch, actions);
                },
            );
        self.parts.recount();
    }
}

impl DriftParts<'_, '_> {
    fn input<'a, W>(
        &'a self,
        world: &'a W,
        tables: &'a Tables,
        side: Side,
    ) -> (DriftInput<'a, W>, &'a Parallel<StepBuffers>) {
        let Self {
            stirred,
            lava_current,
            movers,
            expired,
            buffers,
            commands,
        } = self;
        let pass = DriftInput {
            world,
            tables,
            side,
            stirred,
            lava_current: lava_current.0,
            movers: &movers.0,
            expired: &expired.queues,
            commands,
        };
        (pass, &**buffers)
    }

    fn recount(&mut self) {
        self.movers.0.recount();
        self.expired.queues.recount();
    }
}

struct DriftInput<'a, W> {
    world: &'a W,
    tables: &'a Tables,
    side: Side,
    stirred: &'a StirredTiles,
    lava_current: f64,
    movers: &'a PassQueue<Vec<Entity>>,
    expired: &'a PassQueue<Vec<Expiry>>,
    commands: &'a ParallelCommands<'a, 'a>,
}

impl<'a, W> DriftInput<'a, W> {
    fn moved(&self, entity: Entity) {
        self.movers.push(entity);
    }

    fn section_cache(&self, position: DVec3, held: bool) -> Option<SectionCache<'a, W>>
    where
        W: CollisionWorld,
    {
        if held {
            return None;
        }
        let cache = SectionCache::cover(self.world, position);
        loaded(&cache, position).then_some(cache)
    }

    fn stay(&self, entity: Entity, rest: Mut<'_, Rest>, wake: bool, external: bool) {
        if wake {
            awaken(rest);
        }
        if external {
            self.moved(entity);
        }
    }
}

struct StepSubject {
    key: EntityUuid,
    row: MotionRow,
}

struct Stepping<'a> {
    entity: Entity,
    key: EntityUuid,
    kind: &'a MotionRow,
    dying: Option<&'a Dying>,
    liveness: Liveness,
    tracked: bool,
    start: BodyState,
    looked: [u32; 3],
    steering: Option<&'a Steering>,
    attributes: MotionAttributes,
    no_gravity: bool,
    travel: TravelState,
    wake: bool,
    external: bool,
}

struct Lent<'a> {
    state: &'a mut BodyState,
    orientation: &'a mut OrientationState,
    gait: &'a mut GaitState,
    rest: &'a mut RestState,
    path: &'a mut MovePath,
}

fn step<W: CollisionWorld>(
    stepped: SteppedItem<'_, '_>,
    step_subject: StepSubject,
    age: Mut<'_, Age>,
    pass: &DriftInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let SteppedItem {
        drifter,
        living,
        no_ai,
        steering,
        attributes,
        id,
        timers,
        dying,
    } = stepped;
    let Some((gait, body_rotation, shoved)) = living else {
        return drift(drifter, &step_subject, age, pass, scratch, actions);
    };
    let StepSubject { key, row } = step_subject;
    let turned = body_rotation.is_changed();
    let written = drifter.written() || turned;
    let external = drifter.external() || turned && !body_rotation.is_added();
    let DrifterItem {
        entity,
        kinematics,
        no_gravity,
        mut rest,
        outcome,
        held,
    } = drifter;
    let reread = attributes.as_ref().is_some_and(DetectChanges::is_changed);
    let liveness = liveness(dying);
    let no_ai = no_ai == Some(&NoAi(true));
    let steering = steering.filter(|_| liveness == Liveness::Alive && !no_ai);
    let counting =
        liveness == Liveness::Dying || timers.is_some_and(|timers| timers.state().is_counting());
    let looked = rotations(&kinematics.orientation(&body_rotation));
    let steered = steering.is_some_and(|steering| !steering.is_still());
    if steered || counting || reread {
        awaken(rest.reborrow());
    }
    let start = kinematics.state();
    let wake = written || reread || pass.stirred.wakes(TileKey::at(start.position));
    let Some(cache) = pass.section_cache(start.position, held) else {
        pass.stay(entity, rest.reborrow(), wake, external);
        if id.is_some() {
            pin_path(outcome, start.position);
        }
        return;
    };
    let attributes = attributes.map_or_else(MotionAttributes::default, |attributes| {
        MotionAttributes::of(attributes.instances())
    });
    let at = Stepping {
        entity,
        key,
        kind: &row,
        dying,
        liveness,
        tracked: id.is_some(),
        start,
        looked,
        steering,
        attributes,
        no_gravity: no_gravity.0,
        travel: if no_ai {
            TravelState::Closed
        } else {
            TravelState::Open
        },
        wake,
        external,
    };
    let living = Living {
        kinematics,
        body_rotation,
        gait,
        rest,
        outcome,
        shoved,
    };
    advance(&at, &cache, living, age, pass, scratch, actions);
}

struct Living<'a, 's> {
    kinematics: KinematicsMutItem<'a, 's>,
    body_rotation: Mut<'a, BodyRotation>,
    gait: Mut<'a, Gait>,
    rest: Mut<'a, Rest>,
    outcome: Mut<'a, StepOutcome>,
    shoved: Mut<'a, Shoved>,
}

fn advance<W: CollisionWorld>(
    at: &Stepping<'_>,
    cache: &SectionCache<'_, W>,
    living: Living<'_, '_>,
    mut age: Mut<'_, Age>,
    pass: &DriftInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let Living {
        mut kinematics,
        body_rotation,
        mut gait,
        mut rest,
        mut outcome,
        mut shoved,
    } = living;
    if let Some(expiry) = removed(at) {
        pass.expired.push(expiry);
        if at.tracked {
            pin_path(outcome, at.start.position);
        }
        return;
    }
    let mut body = at.start;
    let mut orientation = kinematics.orientation(&body_rotation);
    if let Some(steering) = at.steering {
        face(&mut orientation, steering);
    }
    let gait_before = *gait.state();
    let rest_before = *rest.state();
    if let Some(velocity) = shoved.bypass_change_detection().0.take() {
        body.velocity = velocity;
        *rest.bypass_change_detection().step() = RestState::Awake;
    }
    let mut path = outcome.path;
    let mut lent = Lent {
        state: &mut body,
        orientation: &mut orientation,
        gait: gait.bypass_change_detection().step(),
        rest: rest.bypass_change_detection().step(),
        path: &mut path,
    };
    let kernel = simulate(at, cache, &mut lent, age.reborrow(), pass, scratch, actions);
    kinematics.store(&body);
    kinematics.store_orientation(body_rotation, &orientation);
    if !gait.state().same_bits(&gait_before) {
        gait.set_changed();
    }
    let climbing = gait.state().climbing;
    if at.kind.climb == ClimbRule::Wall && climbing != gait_before.climbing {
        pass.commands.command_scope(|mut commands| {
            commands.entity(at.entity).try_insert(Climbing(climbing));
        });
    }
    if !rest.state().same_bits(&rest_before) {
        rest.set_changed();
    }
    outcome.set_if_neq(StepOutcome {
        start: at.start.position,
        kernel,
        path,
    });
    if let Some(expiry) = expire(at.entity, at.key, at.kind, age.get()) {
        pass.expired.push(expiry);
    }
}

fn drift<W: CollisionWorld, A: DerefMut<Target = Age>>(
    drifter: DrifterItem<'_, '_>,
    &StepSubject { key, row: ref kind }: &StepSubject,
    mut age: A,
    pass: &DriftInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let written = drifter.written();
    let external = drifter.external();
    let DrifterItem {
        entity,
        mut kinematics,
        no_gravity,
        mut rest,
        mut outcome,
        held,
    } = drifter;
    let no_gravity = no_gravity.0;
    let start = kinematics.state();
    let wake = written || pass.stirred.wakes(TileKey::at(start.position));
    let Some(cache) = pass.section_cache(start.position, held) else {
        pass.stay(entity, rest, wake, external);
        return;
    };
    let view = View::new(&cache, &NoEntities, pass.tables);
    let mut path = outcome.path;
    let rest_before = *rest.state();
    let mut body = start;
    let moving = Moving {
        key,
        kind,
        body: &mut body,
        age: age.get(),
        phase: key.phase_offset(),
        last_path: &mut path,
        rest: rest.bypass_change_detection().step(),
        no_gravity,
        living: None,
    };
    let kernel = tick_entity(view, pass.side, moving, wake, actions, scratch);
    actions.clear();
    if !rest.state().same_bits(&rest_before) {
        rest.set_changed();
    }
    age.advance();
    outcome.set_if_neq(StepOutcome {
        start: start.position,
        kernel,
        path,
    });
    if let Some(expiry) = expire(entity, key, kind, age.get()) {
        pass.expired.push(expiry);
    }
    if same_bits(&start, &body) {
        if external {
            pass.moved(entity);
        }
        return;
    }
    kinematics.store(&body);
    let moved = external
        || body.position != start.position
        || body.flags != start.flags
        || kernel.bounced
        || wake && body.velocity != start.velocity;
    if moved {
        pass.moved(entity);
    }
}

fn pin_path(outcome: Mut<'_, StepOutcome>, position: DVec3) {
    outcome
        .map_unchanged(|outcome| &mut outcome.path)
        .set_if_neq(MovePath::at(position));
}

pub(crate) fn resume_thinking(removed: On<Discard<NoAi>>, mut rests: Query<&mut Rest>) {
    if let Ok(rest) = rests.get_mut(removed.entity) {
        awaken(rest);
    }
}

fn awaken(mut rest: Mut<'_, Rest>) {
    if *rest.state() != RestState::Awake {
        *rest.step() = RestState::Awake;
    }
}

fn face(orientation: &mut OrientationState, steering: &Steering) {
    let wanted = steering.wanted;
    *orientation = OrientationState {
        yaw: wanted.yaw,
        pitch: wanted.pitch,
        head_yaw: wanted.head_yaw,
        ..*orientation
    };
}

fn simulate<W: CollisionWorld>(
    at: &Stepping<'_>,
    cache: &SectionCache<'_, W>,
    lent: &mut Lent<'_>,
    mut age: Mut<'_, Age>,
    pass: &DriftInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) -> TickOutcome {
    let view = View::new(cache, &NoEntities, pass.tables);
    let moving = Moving {
        key: at.key,
        kind: at.kind,
        body: lent.state,
        age: age.get(),
        phase: at.key.phase_offset(),
        last_path: lent.path,
        rest: lent.rest,
        no_gravity: at.no_gravity,
        living: Some(LivingMoving {
            steering: at.steering,
            gait: lent.gait,
            orientation: lent.orientation,
            attributes: at.attributes,
            effects: MotionEffects::default(),
            travel: at.travel,
            walks_on_powder_snow: false,
            liveness: at.liveness,
            lava_current: pass.lava_current,
        }),
    };
    let kernel = tick_entity(view, pass.side, moving, at.wake, actions, scratch);
    actions.clear();
    if let Some(head_yaw_limit) = at.kind.head_yaw_limit {
        turn(at, lent, head_yaw_limit);
    }
    let body = *lent.state;
    let changed = !same_bits(&at.start, &body) || turned(at, lent.orientation);
    age.advance();
    if at.tracked {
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

fn turn(at: &Stepping<'_>, lent: &mut Lent<'_>, head_yaw_limit: f32) {
    let end = lent.state.position;
    let moved = DVec2::new(end.x - at.start.position.x, end.z - at.start.position.z);
    let mut orientation = *lent.orientation;
    let before = (orientation, *lent.gait);
    turn_body(moved, head_yaw_limit, &mut orientation, lent.gait);
    if orientation.same_bits(&before.0) && lent.gait.same_bits(&before.1) {
        return;
    }
    *lent.orientation = orientation;
    *lent.rest = RestState::Awake;
}

fn removed(at: &Stepping<'_>) -> Option<Expiry> {
    let died = at.dying.is_some_and(|dying| dying.state().corpse_removed());
    died.then_some(Expiry {
        entity: at.entity,
        key: at.key,
        cause: ExpiryCause::Death,
    })
}

fn expire(entity: Entity, key: EntityUuid, kind: &MotionRow, age: u32) -> Option<Expiry> {
    let expires = kind.lifetime.is_some_and(|lifetime| age >= lifetime);
    expires.then_some(Expiry {
        entity,
        key,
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
    !held && loaded(world, position)
}

fn loaded<W: CollisionWorld>(world: &W, position: DVec3) -> bool {
    !matches!(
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
