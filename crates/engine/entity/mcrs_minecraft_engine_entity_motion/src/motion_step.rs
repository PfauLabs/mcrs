use bevy_ecs::batching::BatchingStrategy;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::Mut;
use bevy_ecs::world::Ref;
use bevy_utils::Parallel;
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
use mcrs_minecraft_engine_damage::CrowdMember;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HurtTimers;
use mcrs_minecraft_engine_damage::Seat;
use mcrs_minecraft_engine_entity_motion_state::MobIntent;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::same_bits;
use mcrs_minecraft_entity_tick::tick_entity;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::CORPSE_REMOVAL_TICKS;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::Steering;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

use crate::CrowdCandidate;
use crate::CrowdCandidates;
use crate::Expired;
use crate::Expiry;
use crate::ExpiryCause;
use crate::StirredTiles;
use crate::crowd_candidates::CrowdList;
use crate::living_flags::living_flags;
use crate::motion_collection::MoverQueues;
use crate::pass_queue::QueueWriter;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crowding {
    pub rules: PushRules,
    pub damage_type: Option<u32>,
}

const STILL_INPUT: f64 = 1.0e-7;

type Moving<'a> = (
    Entity,
    Mut<'a, MotionState>,
    &'a MotionKind,
    Mut<'a, StepOutcome>,
    Option<Mut<'a, MobIntent>>,
    Option<&'a Steering>,
    Option<Ref<'a, Attributes>>,
    Option<&'a MotionId>,
    Option<&'a HurtTimers>,
    Option<&'a Dying>,
    bool,
);

#[derive(Default)]
pub(crate) struct StepBuffers {
    scratch: Scratch,
    actions: Vec<BlockAction>,
}

#[derive(SystemParam)]
pub struct MotionStep<'w, 's> {
    stirred: Res<'w, StirredTiles>,
    grid: Res<'w, BodyGrid>,
    movers: ResMut<'w, MoverQueues>,
    crowds: ResMut<'w, CrowdCandidates>,
    expired: ResMut<'w, Expired>,
    buffers: Local<'s, Parallel<StepBuffers>>,
    entities: Query<
        'w,
        's,
        (
            Entity,
            &'static mut MotionState,
            &'static MotionKind,
            &'static mut StepOutcome,
            Option<&'static mut MobIntent>,
            Option<&'static Steering>,
            Option<Ref<'static, Attributes>>,
            Option<&'static MotionId>,
            Option<&'static HurtTimers>,
            Option<&'static Dying>,
            Has<MotionHold>,
        ),
    >,
}

impl MotionStep<'_, '_> {
    pub fn run<W: CollisionWorld + Sync>(
        &mut self,
        world: &W,
        tables: &Tables,
        side: Side,
        tick: u64,
        crowding: &Crowding,
    ) {
        let Self {
            stirred,
            grid,
            movers,
            crowds,
            expired,
            buffers,
            entities,
        } = self;
        let movers = movers.0.writer();
        let crowds = crowds.writer();
        let expired = expired.queues.writer();
        let pass = &PassInput {
            world,
            tables,
            side,
            tick,
            crowding,
            stirred,
            grid,
            movers: &movers,
            crowds: &crowds,
            expired: &expired,
        };
        let buffers = &**buffers;
        entities
            .par_iter_mut()
            .batching_strategy(BatchingStrategy::new().batches_per_thread(4))
            .for_each_init(
                || buffers.borrow_local_mut(),
                |buffers, moving| {
                    let StepBuffers { scratch, actions } = &mut **buffers;
                    step(moving, pass, scratch, actions);
                },
            );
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
    movers: &'a QueueWriter<'a, Vec<Entity>>,
    crowds: &'a QueueWriter<'a, CrowdList>,
    expired: &'a QueueWriter<'a, Vec<Expiry>>,
}

impl<W> PassInput<'_, W> {
    fn moved(&self, entity: Entity) {
        self.movers.push(entity);
    }
}

struct Stepping<'a> {
    entity: Entity,
    kind: &'a MotionRow,
    death_time: Option<u8>,
    own: Option<GridRow>,
    start: BodyState,
    looked: Option<[u32; 3]>,
    steering: Option<&'a Steering>,
    attributes: MotionAttributes,
    wake: bool,
    external: bool,
}

fn step<W: CollisionWorld>(
    (entity, mut state, kind, mut outcome, intent, steering, attributes, id, timers, dying, held): Moving<'_>,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    if intent.is_none() && !state.0.is_living() {
        let drifting = Drifting {
            entity,
            state,
            kind,
            outcome,
            held,
        };
        return drift(drifting, pass, scratch, actions);
    }
    let written = state.is_changed();
    let external = written && !state.is_added();
    let reread = attributes.as_ref().is_some_and(DetectChanges::is_changed);
    let attributes = attributes.map_or_else(MotionAttributes::default, |attributes| {
        MotionAttributes::of(attributes.instances())
    });
    let motion = &mut state.bypass_change_detection().0;
    let looked = motion.is_living().then(|| rotations(&motion.orientation));
    let death_time = dying.map(|dying| dying.state().death_time);
    let flags = living_flags(death_time.is_some());
    let steering = steering.filter(|_| death_time.is_none());
    let counting =
        death_time.is_some() || timers.is_some_and(|timers| timers.state().is_counting());
    if steer(motion, death_time.is_some(), intent.as_deref(), steering) || counting || reread {
        motion.rest = RestState::Awake;
    }
    if let Some(mut intent) = intent {
        *intent.bypass_change_detection() = MobIntent::default();
    }
    let start = motion.body;
    let at = Stepping {
        entity,
        kind: &kind.0,
        death_time,
        own: id.and_then(|id| grid_row(motion, &kind.0, attributes.scale, id.0, flags)),
        start,
        looked,
        steering,
        attributes,
        wake: written || reread || pass.stirred.wakes(TileKey::at(start.position)),
        external,
    };
    let cache = SectionCache::cover(pass.world, start.position);
    let cache = takes_step(&cache, start.position, held).then_some(cache);
    let changed = if let Some(cache) = cache {
        if let Some(expiry) = removed(&at, motion) {
            pass.expired.push(expiry);
            false
        } else {
            let changed = simulate(
                &at,
                &cache,
                motion,
                outcome.reborrow(),
                pass,
                scratch,
                actions,
            );
            if let Some(expiry) = expire(&at, motion) {
                pass.expired.push(expiry);
            }
            changed
        }
    } else {
        if at.wake {
            motion.rest = RestState::Awake;
        }
        let turned = turned(&at, motion);
        if external || turned {
            pass.moved(entity);
        }
        turned
    };
    let row = at.own.and_then(|own| {
        motion.last_path = MovePath {
            start: start.position,
            end: motion.body.position,
        };
        grid_row(motion, &kind.0, at.attributes.scale, own.id, flags)
    });
    if changed || at.own.is_some() && row != at.own {
        state.set_changed();
    }
}

struct Drifting<'a> {
    entity: Entity,
    state: Mut<'a, MotionState>,
    kind: &'a MotionKind,
    outcome: Mut<'a, StepOutcome>,
    held: bool,
}

fn drift<W: CollisionWorld>(
    drifting: Drifting<'_>,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) {
    let Drifting {
        entity,
        mut state,
        kind,
        mut outcome,
        held,
    } = drifting;
    let written = state.is_changed();
    let external = written && !state.is_added();
    let motion = &mut state.bypass_change_detection().0;
    let start = motion.body;
    let wake = written || pass.stirred.wakes(TileKey::at(start.position));
    let skipped = |motion: &mut EntityState| {
        if wake {
            motion.rest = RestState::Awake;
        }
        if external {
            pass.moved(entity);
        }
    };
    let cache = SectionCache::cover(pass.world, start.position);
    if !takes_step(&cache, start.position, held) {
        return skipped(motion);
    }
    let view = View::new(&cache, &NoBodies, pass.tables);
    let moving = motion.moving(&kind.0, None, MotionAttributes::default(), Liveness::Alive);
    let kernel = tick_entity(view, pass.side, moving, wake, actions, scratch);
    actions.clear();
    motion.age = motion.age.wrapping_add(1);
    let stepped_at = Some(pass.tick);
    outcome.bypass_change_detection().stepped_at = stepped_at;
    outcome.set_if_neq(StepOutcome {
        start: start.position,
        kernel,
        stepped_at,
    });
    if (kind.0.lifetime).is_some_and(|lifetime| motion.age >= lifetime) {
        let expiry = Expiry {
            entity,
            key: motion.key,
            cause: ExpiryCause::Lifetime,
        };
        pass.expired.push(expiry);
    }
    if same_bits(&start, &motion.body) {
        if external {
            pass.moved(entity);
        }
        return;
    }
    let body = motion.body;
    state.set_changed();
    let moved = external
        || body.position != start.position
        || body.flags != start.flags
        || kernel.bounced
        || wake && body.velocity != start.velocity;
    if moved {
        pass.moved(entity);
    }
}

fn simulate<W: CollisionWorld>(
    at: &Stepping<'_>,
    cache: &SectionCache<'_, W>,
    motion: &mut EntityState,
    mut outcome: Mut<'_, StepOutcome>,
    pass: &PassInput<'_, W>,
    scratch: &mut Scratch,
    actions: &mut Vec<BlockAction>,
) -> bool {
    let crowd = at
        .own
        .and_then(|own| Some((own, push(pass, at, &own, motion, scratch)?)));
    let view = View::new(cache, pass.grid, pass.tables);
    let liveness = if at.death_time.is_some() {
        Liveness::Dying
    } else {
        Liveness::Alive
    };
    let moving = motion.moving(at.kind, at.steering, at.attributes, liveness);
    let kernel = tick_entity(view, pass.side, moving, at.wake, actions, scratch);
    actions.clear();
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
        let position = motion.body.position;
        let candidate = CrowdCandidate::new(
            at.entity,
            own.key,
            position,
            crowd.candidates,
            crowd.free_candidates,
        );
        pass.crowds.scope(|list| list.push(candidate, members));
    }
    let body = motion.body;
    let changed = !same_bits(&at.start, &body) || turned(at, motion);
    motion.age = motion.age.wrapping_add(1);
    let stepped_at = Some(pass.tick);
    outcome.bypass_change_detection().stepped_at = stepped_at;
    outcome.set_if_neq(StepOutcome {
        start: at.start.position,
        kernel,
        stepped_at,
    });
    let start = at.start;
    let moved = at.external
        || changed
            && (at.looked.is_some()
                || body.position != start.position
                || body.flags != start.flags
                || kernel.bounced
                || at.wake && body.velocity != start.velocity);
    if moved {
        pass.moved(at.entity);
    }
    changed
}

fn push<W>(
    pass: &PassInput<'_, W>,
    at: &Stepping<'_>,
    own: &GridRow,
    motion: &mut EntityState,
    scratch: &mut Scratch,
) -> Option<PushOutcome> {
    let rules = &pass.crowding.rules;
    let stream = KeyedStream::new(&motion.key, pass.tick);
    let velocity = &mut motion.body.velocity;
    let pushed = push_entity(pass.grid, own, rules, &stream, velocity, scratch);
    let crowded = rules.max_entity_cramming > 0
        && i64::from(pushed.candidates) > i64::from(rules.max_entity_cramming) - 1;
    if pushed.pushed || crowded {
        motion.rest = RestState::Awake;
    }
    let alive = motion.is_living() && at.death_time.is_none();
    (pushed.crowd_damage && pass.crowding.damage_type.is_some() && alive).then_some(pushed)
}

fn removed(at: &Stepping<'_>, motion: &EntityState) -> Option<Expiry> {
    let living = motion.is_living();
    let died = at
        .death_time
        .filter(|_| living)
        .is_some_and(|ticks| ticks >= CORPSE_REMOVAL_TICKS);
    died.then_some(Expiry {
        entity: at.entity,
        key: motion.key,
        cause: ExpiryCause::Death,
    })
}

fn expire(at: &Stepping<'_>, motion: &EntityState) -> Option<Expiry> {
    let expires = (at.kind.lifetime).is_some_and(|lifetime| motion.age >= lifetime);
    expires.then_some(Expiry {
        entity: at.entity,
        key: motion.key,
        cause: ExpiryCause::Lifetime,
    })
}

fn steer(
    motion: &mut EntityState,
    dying: bool,
    intent: Option<&MobIntent>,
    steering: Option<&Steering>,
) -> bool {
    if !motion.is_living() || dying {
        return false;
    }
    if let Some(intent) = intent {
        apply_intent(intent, &mut motion.orientation);
    }
    steering.is_some_and(|steering| steering.input.length_squared() >= STILL_INPUT || steering.jump)
}

fn apply_intent(intent: &MobIntent, orientation: &mut OrientationState) {
    let turns = [
        (intent.yaw, &mut orientation.yaw),
        (intent.pitch, &mut orientation.pitch),
        (intent.head_yaw, &mut orientation.head_yaw),
        (intent.body_yaw, &mut orientation.body_yaw),
    ];
    for (turn, angle) in turns {
        if let Some(turn) = turn {
            *angle = turn;
        }
    }
}

fn turned(at: &Stepping<'_>, motion: &EntityState) -> bool {
    at.looked.is_some_and(|looked| {
        motion.is_living().then(|| rotations(&motion.orientation)) != Some(looked)
    })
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
