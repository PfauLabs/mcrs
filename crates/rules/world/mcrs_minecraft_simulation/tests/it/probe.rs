use glam::Vec3;
use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, BlockFacts, FactFlags, Movement, PlaceRequest, Placement, StateFacts,
    StepBlocks, StepSchedule, StepUpdates, StepWrites, WriteKind, WriteRefusal,
};
use mcrs_minecraft_chunk::SectionStates;
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::{Direction, DirectionSet};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_random_tick::{
    BlockUpdateFlags, GameTick, RandomHit, RandomTickTable, SectionStreams, ShardId, StreamSeed,
    SubTick, TickingPositions, TickingSectionMut, draw_random_picks,
};
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_simulation::{
    BlockShard, Env, KernelConfig, Message, MessageBody, Phase, PlaceInput, PlaceWrite,
    SectionProperties, SimulatedSections, StepAt, StepError, StepOutput, StepState,
};
use mcrs_minecraft_simulation_queue::{BlockEvent, OrderingPolicy, SemanticOrder, TickQueue};
use mcrs_minecraft_volume::{
    Access, BlockVolume, BlockVolumeMut, Denied, PaletteBuffer, Unavailable, Volume,
};
use mcrs_minecraft_volume_paletted::{PalettedSection, PalettedSectionMut};
use mcrs_minecraft_voxel_shape::Aabb as ShapeBox;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProbeBlock(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProbeFluid(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeKinds;

impl Kinds for ProbeKinds {
    type Block = ProbeBlock;
    type Fluid = ProbeFluid;
}

pub const STATES: usize = 22;

const fn state(number: u16) -> BlockStateId {
    match BlockStateId::checked(number, STATES) {
        Some(state) => state,
        None => panic!("state outside the probe table"),
    }
}

pub const AIR: BlockStateId = state(0);
pub const VOID_AIR: BlockStateId = state(1);
pub const A: BlockStateId = state(2);
pub const A_OTHER: BlockStateId = state(3);
pub const B: BlockStateId = state(4);
pub const C: BlockStateId = state(5);
pub const FLOWING: BlockStateId = state(7);
pub const SOURCE: BlockStateId = state(8);
pub const RAIL_FLAT: BlockStateId = state(9);
pub const RAIL_SLOPED: BlockStateId = state(10);
pub const STACK: BlockStateId = state(11);
pub const STACK_CHANGED: BlockStateId = state(12);
pub const NEEDS_SUPPORT: BlockStateId = state(13);
pub const NEEDS_SUPPORT_WET: BlockStateId = state(14);
pub const WIRE: BlockStateId = state(15);
pub const COMPARATOR: BlockStateId = state(16);
pub const CONDUCTOR: BlockStateId = state(17);
pub const CONTAINER: BlockStateId = state(18);
pub const WIRE_NS: BlockStateId = state(19);
pub const WIRE_EW: BlockStateId = state(20);
pub const WIRE_ALL: BlockStateId = state(21);

pub const BLOCK_A: ProbeBlock = ProbeBlock(10);
pub const BLOCK_B: ProbeBlock = ProbeBlock(11);
pub const BLOCK_C: ProbeBlock = ProbeBlock(12);
pub const BLOCK_NEEDS_SUPPORT: ProbeBlock = ProbeBlock(42);
pub const BLOCK_COMPARATOR: ProbeBlock = ProbeBlock(50);
pub const BLOCK_CONDUCTOR: ProbeBlock = ProbeBlock(51);
pub const BLOCK_CONTAINER: ProbeBlock = ProbeBlock(52);
pub const WATER: ProbeFluid = ProbeFluid(1);

const BLOCKS: [u16; STATES] = [
    0, 1, 10, 10, 11, 12, 13, 20, 21, 30, 30, 40, 41, 42, 42, 44, 50, 51, 52, 44, 44, 44,
];

pub static FACTS: LazyLock<BlockFacts<ProbeKinds>> = LazyLock::new(|| {
    let rows = (0..STATES).map(|number| facts_of(state(number as u16)));
    BlockFacts::from_rows(rows.collect(), FULL_CUBE.to_vec(), VOID_AIR, ProbeBlock(0))
        .expect("the probe rows fit the table")
});

pub fn is_air(state: BlockStateId) -> bool {
    FACTS.is(state, FactFlags::AIR)
}

fn facts_of(state: BlockStateId) -> StateFacts<ProbeKinds> {
    let block = ProbeBlock(BLOCKS[state.index()]);
    let wet = matches!(state, FLOWING | SOURCE | NEEDS_SUPPORT_WET);
    let flags = match (state, block) {
        (AIR | VOID_AIR, _) => FactFlags::AIR,
        (_, ProbeBlock(30)) => FactFlags::RAIL,
        (_, ProbeBlock(44)) => FactFlags::REDSTONE_WIRE,
        (_, BLOCK_COMPARATOR) => FactFlags::COMPARATOR,
        (_, BLOCK_CONDUCTOR) => FactFlags::REDSTONE_CONDUCTOR,
        (_, BLOCK_CONTAINER) => FactFlags::ANALOG_OUTPUT,
        _ => FactFlags::empty(),
    };
    let sides: &[Direction] = match state {
        WIRE_NS => &[Direction::North, Direction::South],
        WIRE_EW => &[Direction::East, Direction::West],
        WIRE_ALL => &[
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ],
        _ => &[],
    };
    let mut wire = DirectionSet::default();
    for side in sides {
        wire.insert(*side);
    }
    StateFacts {
        fluid: wet.then_some(WATER),
        flags,
        wire,
        block_of_fluid: if wet { SOURCE } else { AIR },
        collision_boxes: if state == A { 0..1 } else { 0..0 },
        ..StateFacts::plain(block)
    }
}

const FULL_CUBE: [ShapeBox; 1] = [ShapeBox {
    min: Vec3::ZERO,
    max: Vec3::ONE,
}];

#[derive(Default)]
pub struct ProbeOccupants(pub Vec<Aabb>);

impl Occupants for ProbeOccupants {
    fn occupants(&self, query: Aabb, _except: EntityUuid, out: &mut Vec<Aabb>) {
        out.extend(self.0.iter().filter(|bounds| bounds.intersects(&query)));
    }
}

pub fn at(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

pub fn draw_hits(
    section: SectionPos,
    ticking: &[u16],
    speed: u32,
    streams: SectionStreams,
    hits: &mut Vec<RandomHit>,
) {
    let mut picks = Vec::new();
    draw_random_picks(section, ticking.len(), speed, streams, &mut picks);
    hits.extend(
        picks
            .into_iter()
            .filter_map(|pick| RandomHit::of(section, ticking, pick)),
    );
}

pub fn section(x: i32, y: i32, z: i32) -> SectionPos {
    SectionPos::new(x, y, z)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    BlockTick,
    FluidTick,
    BlockEvent,
    Placed,
    Removed,
    Neighbour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    WillTick,
    HasScheduled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Hook {
        now: i64,
        hook: Hook,
        pos: BlockPos,
        state: BlockStateId,
    },
    Removed {
        now: i64,
        pos: BlockPos,
        old: BlockStateId,
        moved_by_piston: bool,
    },
    Placed {
        now: i64,
        pos: BlockPos,
        new: BlockStateId,
        old: BlockStateId,
        moved_by_piston: bool,
    },
    Answer {
        now: i64,
        query: Query,
        pos: BlockPos,
        value: bool,
    },
    Set {
        now: i64,
        pos: BlockPos,
        result: bool,
    },
    Read {
        now: i64,
        pos: BlockPos,
        result: Result<BlockStateId, Unavailable>,
    },
    Neighbour {
        pos: BlockPos,
        state: BlockStateId,
        source: ProbeBlock,
        moved_by_piston: bool,
    },
    Shape {
        pos: BlockPos,
        state: BlockStateId,
        from: Direction,
        neighbour: BlockPos,
        neighbour_state: BlockStateId,
    },
    Mark(u8),
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    ScheduleBlock {
        pos: BlockPos,
        block: ProbeBlock,
        delay: i32,
    },
    ScheduleFluid {
        pos: BlockPos,
        fluid: ProbeFluid,
        delay: i32,
    },
    QueueEvent {
        pos: BlockPos,
        block: ProbeBlock,
        a: i32,
        b: i32,
    },
    Set {
        pos: BlockPos,
        state: BlockStateId,
        flags: u32,
        limit: u16,
    },
    AskWillTick {
        pos: BlockPos,
        block: ProbeBlock,
    },
    AskHasScheduled {
        pos: BlockPos,
        block: ProbeBlock,
    },
    Read {
        pos: BlockPos,
    },
    UpdateNeighbour {
        target: BlockPos,
        source: ProbeBlock,
    },
    UpdateNeighbours {
        source: BlockPos,
        block: ProbeBlock,
    },
    UpdateNeighbourWithState {
        target: BlockPos,
        state: BlockStateId,
        source: ProbeBlock,
    },
    Mark(u8),
}

#[derive(Clone, Debug)]
pub struct Rule {
    hook: Hook,
    at: BlockPos,
    actions: Vec<Action>,
    once: bool,
    answer: bool,
}

impl Rule {
    pub fn on(hook: Hook, at: BlockPos, actions: Vec<Action>) -> Self {
        Self {
            hook,
            at,
            actions,
            once: false,
            answer: true,
        }
    }

    pub fn once(mut self) -> Self {
        self.once = true;
        self
    }

    pub fn answering(mut self, answer: bool) -> Self {
        self.answer = answer;
        self
    }
}

pub struct ProbeBehaviour {
    pub placement: Option<Placement>,
    rules: Vec<Rule>,
    fired: Mutex<Vec<bool>>,
    log: Mutex<Vec<Entry>>,
    nesting: AtomicU32,
    deepest: AtomicU32,
}

impl ProbeBehaviour {
    pub fn new(rules: Vec<Rule>) -> Self {
        let fired = Mutex::new(vec![false; rules.len()]);
        Self {
            placement: None,
            rules,
            fired,
            log: Mutex::new(Vec::new()),
            nesting: AtomicU32::new(0),
            deepest: AtomicU32::new(0),
        }
    }

    pub fn deepest_nesting(&self) -> u32 {
        self.deepest.load(Ordering::Relaxed)
    }

    pub fn log(&self) -> Vec<Entry> {
        self.log.lock().expect("log lock").clone()
    }

    fn push(&self, entry: Entry) {
        self.log.lock().expect("log lock").push(entry);
    }

    fn matching(&self, hook: Hook, at: BlockPos) -> Vec<(Vec<Action>, bool)> {
        let mut fired = self.fired.lock().expect("fired lock");
        let mut matched = Vec::new();
        for (index, rule) in self.rules.iter().enumerate() {
            let spent = rule.once && fired.get(index).copied().unwrap_or(false);
            if rule.hook == hook && rule.at == at && !spent {
                if let Some(slot) = fired.get_mut(index) {
                    *slot = true;
                }
                matched.push((rule.actions.clone(), rule.answer));
            }
        }
        matched
    }

    fn run<W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>>(
        &self,
        cx: &mut W,
        hook: Hook,
        at: BlockPos,
    ) -> bool {
        let mut answer = true;
        for (actions, rule_answer) in self.matching(hook, at) {
            answer = rule_answer;
            for action in actions {
                self.act(cx, action);
            }
        }
        answer
    }

    fn act<W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>>(
        &self,
        cx: &mut W,
        action: Action,
    ) {
        let now = cx.now().0;
        match action {
            Action::ScheduleBlock { pos, block, delay } => {
                cx.schedule_block_tick(pos, block, delay, TickUrgency::Normal);
            }
            Action::ScheduleFluid { pos, fluid, delay } => {
                cx.schedule_fluid_tick(pos, fluid, delay, TickUrgency::Normal);
            }
            Action::QueueEvent { pos, block, a, b } => cx.queue_block_event(pos, block, a, b),
            Action::Set {
                pos,
                state,
                flags,
                limit,
            } => {
                let flags = BlockUpdateFlags::from_bits_retain(flags);
                let result = cx.set(pos, state, flags, limit);
                self.push(Entry::Set { now, pos, result });
            }
            Action::AskWillTick { pos, block } => {
                let value = cx.will_tick_this_tick(pos, block);
                self.push(Entry::Answer {
                    now,
                    query: Query::WillTick,
                    pos,
                    value,
                });
            }
            Action::AskHasScheduled { pos, block } => {
                let value = cx.has_scheduled_block_tick(pos, block);
                self.push(Entry::Answer {
                    now,
                    query: Query::HasScheduled,
                    pos,
                    value,
                });
            }
            Action::Read { pos } => {
                let result = cx.state(pos);
                self.push(Entry::Read { now, pos, result });
            }
            Action::UpdateNeighbour { target, source } => cx.update_neighbour(target, source),
            Action::UpdateNeighbours { source, block } => cx.update_neighbours(source, block, None),
            Action::UpdateNeighbourWithState {
                target,
                state,
                source,
            } => cx.update_neighbour_with_state(target, state, source, Movement::InPlace),
            Action::Mark(label) => self.push(Entry::Mark(label)),
        }
    }
}

impl BlockBehaviour<ProbeKinds> for ProbeBehaviour {
    fn block_tick<
        W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>,
    >(
        &self,
        cx: &mut W,
        at: BlockPos,
        state: BlockStateId,
    ) {
        self.push(Entry::Hook {
            now: cx.now().0,
            hook: Hook::BlockTick,
            pos: at,
            state,
        });
        self.run(cx, Hook::BlockTick, at);
    }

    fn fluid_tick<
        W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>,
    >(
        &self,
        cx: &mut W,
        at: BlockPos,
        state: BlockStateId,
        _fluid: ProbeFluid,
    ) {
        self.push(Entry::Hook {
            now: cx.now().0,
            hook: Hook::FluidTick,
            pos: at,
            state,
        });
        self.run(cx, Hook::FluidTick, at);
    }

    fn block_event<
        W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>,
    >(
        &self,
        cx: &mut W,
        at: BlockPos,
        state: BlockStateId,
        _a: i32,
        _b: i32,
    ) -> bool {
        self.push(Entry::Hook {
            now: cx.now().0,
            hook: Hook::BlockEvent,
            pos: at,
            state,
        });
        self.run(cx, Hook::BlockEvent, at)
    }

    fn removed<W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>>(
        &self,
        cx: &mut W,
        at: BlockPos,
        old: BlockStateId,
        moved_by_piston: bool,
    ) {
        self.push(Entry::Removed {
            now: cx.now().0,
            pos: at,
            old,
            moved_by_piston,
        });
        self.run(cx, Hook::Removed, at);
    }

    fn placed<W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>>(
        &self,
        cx: &mut W,
        at: BlockPos,
        new: BlockStateId,
        old: BlockStateId,
        moved_by_piston: bool,
    ) {
        self.push(Entry::Placed {
            now: cx.now().0,
            pos: at,
            new,
            old,
            moved_by_piston,
        });
        self.run(cx, Hook::Placed, at);
    }

    fn neighbour_changed<
        W: StepBlocks + StepWrites + StepSchedule<ProbeKinds> + StepUpdates<ProbeKinds>,
    >(
        &self,
        cx: &mut W,
        at: BlockPos,
        state: BlockStateId,
        source: ProbeBlock,
        movement: Movement,
    ) {
        let depth = self.nesting.fetch_add(1, Ordering::Relaxed) + 1;
        self.deepest.fetch_max(depth, Ordering::Relaxed);
        self.push(Entry::Neighbour {
            pos: at,
            state,
            source,
            moved_by_piston: movement == Movement::ByPiston,
        });
        self.run(cx, Hook::Neighbour, at);
        self.nesting.fetch_sub(1, Ordering::Relaxed);
    }

    fn place(
        &self,
        request: &PlaceRequest,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<Placement, WriteRefusal> {
        if let Some(placement) = self.placement {
            return Ok(placement);
        }
        let unloaded = |_| WriteRefusal::Unloaded;
        let target = if is_air(read(request.clicked).map_err(unloaded)?) {
            request.clicked
        } else {
            offset(request.clicked, request.face)
        };
        if !is_air(read(target).map_err(unloaded)?) {
            return Err(WriteRefusal::NotPlaceable);
        }
        let east = read(offset(target, Direction::East)).map_err(unloaded)?;
        let west = read(offset(target, Direction::West)).map_err(unloaded)?;
        let state = match request.held {
            B if east == A => C,
            A_OTHER if west == A => C,
            other => other,
        };
        let stays = state != NEEDS_SUPPORT
            || !is_air(read(offset(target, Direction::Down)).map_err(unloaded)?);
        if stays {
            Ok(Placement {
                target,
                state,
                additional: None,
            })
        } else {
            Err(WriteRefusal::Unsupported)
        }
    }

    fn adapt_state(
        &self,
        state: BlockStateId,
        at: BlockPos,
        listed: PropertySet,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<BlockStateId, Unavailable> {
        let east = read(offset(at, Direction::East))?;
        Ok(match state {
            B if east == A && !listed.contains(0) => C,
            other => other,
        })
    }

    fn update_shape<W: StepBlocks + StepSchedule<ProbeKinds>>(
        &self,
        _cx: &mut W,
        at: BlockPos,
        state: BlockStateId,
        from: Direction,
        neighbour: BlockPos,
        neighbour_state: BlockStateId,
    ) -> BlockStateId {
        self.push(Entry::Shape {
            pos: at,
            state,
            from,
            neighbour,
            neighbour_state,
        });
        let supported = from != Direction::Down || !is_air(neighbour_state);
        match state {
            STACK if from == Direction::Down => STACK_CHANGED,
            NEEDS_SUPPORT | NEEDS_SUPPORT_WET if !supported => AIR,
            _ => state,
        }
    }
}

#[derive(Clone)]
pub struct Host {
    pub write_access: VecDeque<Result<(), Denied>>,
    bounds: BoundingBox,
    sections: HashMap<SectionPos, SectionStates>,
    overrides: HashMap<SectionPos, Access>,
    properties: HashMap<SectionPos, SectionProperties>,
    random_table: RandomTickTable,
    ticking: HashMap<SectionPos, TickingPositions>,
}

impl Host {
    pub fn new() -> Self {
        Self::within(BoundingBox {
            min: BlockPos::new(-512, -64, -512),
            max: BlockPos::new(511, 319, 511),
        })
    }

    pub fn tall() -> Self {
        Self::within(BoundingBox {
            min: BlockPos::new(-512, -64, -512),
            max: BlockPos::new(1535, 1023, 511),
        })
    }

    fn within(bounds: BoundingBox) -> Self {
        Self {
            write_access: VecDeque::new(),
            bounds,
            sections: HashMap::new(),
            overrides: HashMap::new(),
            properties: HashMap::new(),
            random_table: RandomTickTable::default(),
            ticking: HashMap::new(),
        }
    }

    pub fn insert(&mut self, at: SectionPos, state: BlockStateId) {
        assert!(at.is_inside(self.bounds), "section inside the bounds");
        self.sections.insert(at, SectionStates::Homogeneous(state));
        self.ticking.insert(at, TickingPositions::default());
        self.list_random_ticks(at);
    }

    pub fn put(&mut self, pos: BlockPos, state: BlockStateId) {
        self.set_block(pos, state).expect("loaded section");
    }

    pub fn set_random_ticks(&mut self, table: RandomTickTable) {
        self.random_table = table;
        let sections: Vec<SectionPos> = self.ticking.keys().copied().collect();
        for section in sections {
            self.list_random_ticks(section);
        }
    }

    fn list_random_ticks(&mut self, at: SectionPos) {
        let (Some(states), Some(ticking)) = (self.sections.get(&at), self.ticking.get_mut(&at))
        else {
            return;
        };
        ticking.rebuild(
            &PalettedSection(states),
            &self.random_table,
            &mut PaletteBuffer::default(),
        );
    }

    pub fn random_ticking(&self, section: SectionPos) -> &[u16] {
        self.ticking.get(&section).map_or(&[], |ticking| ticking)
    }

    pub fn draw_hits(&self, sections: &[SectionPos], speed: u32, now: i64) -> Vec<RandomHit> {
        let streams = StreamSeed::new(4, "minecraft:overworld").sections(GameTick(now));
        let mut hits = Vec::new();
        for &section in sections {
            draw_hits(
                section,
                self.random_ticking(section),
                speed,
                streams,
                &mut hits,
            );
        }
        hits
    }

    pub fn set_access(&mut self, at: SectionPos, access: Access) {
        self.overrides.insert(at, access);
    }

    pub fn set_properties(&mut self, at: SectionPos, properties: SectionProperties) {
        self.properties.insert(at, properties);
    }

    pub fn state(&self, pos: BlockPos) -> BlockStateId {
        self.block(pos).expect("loaded section")
    }
}

impl Volume for Host {
    fn bounds(&self) -> BoundingBox {
        self.bounds
    }

    fn access(&self, section: SectionPos) -> Access {
        let held = if !section.intersects(self.bounds) {
            Access::Outside
        } else if self.sections.contains_key(&section) {
            Access::Write
        } else {
            Access::Unloaded
        };
        self.overrides
            .get(&section)
            .map_or(held, |overridden| held.min(*overridden))
    }
}

impl BlockVolume for Host {
    type Section<'a> = PalettedSection<'a>;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        self.access(at).check_read()?;
        self.sections
            .get(&at)
            .map(PalettedSection)
            .ok_or(Unavailable::Unloaded)
    }
}

impl BlockVolumeMut for Host {
    type SectionMut<'a> = TickingSectionMut<'a, PalettedSectionMut<'a>>;

    fn section_mut(&mut self, at: SectionPos) -> Result<Self::SectionMut<'_>, Denied> {
        if let Some(access) = self.write_access.pop_front() {
            access?;
        }
        self.access(at).check_write()?;
        let section = self
            .sections
            .get_mut(&at)
            .map(PalettedSectionMut)
            .ok_or(Denied::Unloaded)?;
        Ok(match self.ticking.get_mut(&at) {
            Some(ticking) => TickingSectionMut::new(section, ticking, &self.random_table),
            None => TickingSectionMut::untracked(section),
        })
    }
}

impl SimulatedSections for Host {
    fn properties(&self, section: SectionPos) -> SectionProperties {
        self.properties
            .get(&section)
            .copied()
            .unwrap_or(SectionProperties::all())
    }
}

pub struct Runner {
    pub shard: BlockShard<ProbeKinds>,
    pub block_ticks: TickQueue<ProbeBlock>,
    pub fluid_ticks: TickQueue<ProbeFluid>,
    pub host: Host,
    pub behaviour: ProbeBehaviour,
    pub config: KernelConfig,
    pub partition: ShardId,
    pub entities: ProbeOccupants,
}

impl Runner {
    pub fn new(host: Host, rules: Vec<Rule>) -> Self {
        Self {
            shard: BlockShard::new(),
            block_ticks: TickQueue::new(),
            fluid_ticks: TickQueue::new(),
            host,
            behaviour: ProbeBehaviour::new(rules),
            config: KernelConfig::default(),
            partition: ShardId(0),
            entities: ProbeOccupants::default(),
        }
    }

    pub fn step_into(
        &mut self,
        now: i64,
        phase: Phase,
        inbound: &[Message<ProbeKinds>],
        out: &mut StepOutput<ProbeKinds>,
    ) -> Result<(), StepError> {
        self.step_into_with_policy(now, phase, inbound, &SemanticOrder, out)
    }

    fn step_into_with_policy<P: OrderingPolicy>(
        &mut self,
        now: i64,
        phase: Phase,
        inbound: &[Message<ProbeKinds>],
        policy: &P,
        out: &mut StepOutput<ProbeKinds>,
    ) -> Result<(), StepError> {
        let env = Env {
            partition: self.partition,
            facts: &FACTS,
            behaviour: &self.behaviour,
            policy,
            config: &self.config,
        };
        let at = StepAt {
            now: GameTick(now),
            phase,
        };
        env.step(
            StepState {
                shard: &mut self.shard,
                block_ticks: &mut self.block_ticks,
                fluid_ticks: &mut self.fluid_ticks,
            },
            at,
            &mut self.host,
            inbound,
            out,
        )
    }

    pub fn place(&mut self, now: i64, write: &PlaceWrite) -> StepOutput<ProbeKinds> {
        let env = Env {
            partition: self.partition,
            facts: &FACTS,
            behaviour: &self.behaviour,
            policy: &SemanticOrder,
            config: &self.config,
        };
        let mut out = StepOutput::default();
        env.place(
            StepState {
                shard: &mut self.shard,
                block_ticks: &mut self.block_ticks,
                fluid_ticks: &mut self.fluid_ticks,
            },
            GameTick(now),
            &mut self.host,
            PlaceInput {
                write,
                entities: &self.entities,
            },
            &mut out,
        )
        .expect("owned section");
        out
    }

    pub fn step_with_policy<P: OrderingPolicy>(
        &mut self,
        now: i64,
        phase: Phase,
        inbound: &[Message<ProbeKinds>],
        policy: &P,
    ) -> Result<StepOutput<ProbeKinds>, StepError> {
        let mut out = StepOutput::default();
        self.step_into_with_policy(now, phase, inbound, policy, &mut out)?;
        Ok(out)
    }

    pub fn step(
        &mut self,
        now: i64,
        phase: Phase,
        inbound: &[Message<ProbeKinds>],
    ) -> Result<StepOutput<ProbeKinds>, StepError> {
        let mut out = StepOutput::default();
        self.step_into(now, phase, inbound, &mut out)?;
        Ok(out)
    }

    pub fn level_tick(
        &mut self,
        now: i64,
        inbound: &[Message<ProbeKinds>],
    ) -> StepOutput<ProbeKinds> {
        let mut out = StepOutput::default();
        self.step_into(now, Phase::BlockTicks, inbound, &mut out)
            .expect("inbound messages owned");
        for phase in [Phase::FluidTicks, Phase::BlockEvents] {
            self.step_into(now, phase, &[], &mut out)
                .expect("no inbound messages");
        }
        out
    }
}

pub fn stamp(tick: i64, counter: u32) -> SubTick {
    SubTick::runtime(GameTick(tick), counter)
}

pub fn inbound(stamp: SubTick, body: MessageBody<ProbeKinds>) -> Message<ProbeKinds> {
    Message { stamp, body }
}

fn message(counter: u32, body: MessageBody<ProbeKinds>) -> Message<ProbeKinds> {
    inbound(stamp(1, counter), body)
}

pub fn block_tick_message(
    counter: u32,
    pos: BlockPos,
    block: ProbeBlock,
    due: i64,
) -> Message<ProbeKinds> {
    message(
        counter,
        MessageBody::BlockTick {
            pos,
            block,
            due: GameTick(due),
            priority: TickUrgency::Normal,
        },
    )
}

pub fn fluid_tick_message(
    counter: u32,
    pos: BlockPos,
    fluid: ProbeFluid,
    due: i64,
) -> Message<ProbeKinds> {
    message(
        counter,
        MessageBody::FluidTick {
            pos,
            fluid,
            due: GameTick(due),
            priority: TickUrgency::Normal,
        },
    )
}

pub fn event_message(counter: u32, pos: BlockPos, block: ProbeBlock) -> Message<ProbeKinds> {
    message(
        counter,
        MessageBody::Event(BlockEvent {
            pos,
            block,
            a: 0,
            b: 0,
        }),
    )
}

pub fn set_message(
    counter: u32,
    pos: BlockPos,
    state: BlockStateId,
    flags: u32,
) -> Message<ProbeKinds> {
    limited_set_message(counter, pos, state, flags, 512)
}

pub fn limited_set_message(
    counter: u32,
    pos: BlockPos,
    state: BlockStateId,
    flags: u32,
    limit: u16,
) -> Message<ProbeKinds> {
    message(
        counter,
        MessageBody::Set {
            kind: WriteKind::Set,
            pos,
            state,
            flags: BlockUpdateFlags::from_bits_retain(flags),
            limit,
        },
    )
}

pub const NEIGHBOUR_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
];

pub const SHAPE_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
    Direction::Down,
    Direction::Up,
];

pub fn offset(pos: BlockPos, direction: Direction) -> BlockPos {
    let normal = direction.normal();
    at(pos.x + normal.x, pos.y + normal.y, pos.z + normal.z)
}

pub fn around(pos: BlockPos, order: &[Direction; 6]) -> Vec<BlockPos> {
    order.iter().map(|d| offset(pos, *d)).collect()
}

pub fn filled(sections: &[(i32, i32, i32)]) -> Host {
    let mut host = Host::new();
    for (x, y, z) in sections {
        host.insert(section(*x, *y, *z), A);
    }
    host
}

pub fn neighbour_entries(log: &[Entry]) -> Vec<(BlockPos, BlockStateId, ProbeBlock)> {
    log.iter()
        .filter_map(|entry| match entry {
            Entry::Neighbour {
                pos, state, source, ..
            } => Some((*pos, *state, *source)),
            _ => None,
        })
        .collect()
}

pub fn shape_entries(log: &[Entry]) -> Vec<(BlockPos, Direction, BlockPos, BlockStateId)> {
    log.iter()
        .filter_map(|entry| match entry {
            Entry::Shape {
                pos,
                from,
                neighbour,
                neighbour_state,
                ..
            } => Some((*pos, *from, *neighbour, *neighbour_state)),
            _ => None,
        })
        .collect()
}

pub fn neighbour_rule(at: BlockPos, actions: Vec<Action>) -> Rule {
    Rule::on(Hook::Neighbour, at, actions)
}

pub fn place_write(clicked: BlockPos, held: BlockStateId) -> PlaceWrite {
    PlaceWrite {
        request: PlaceRequest {
            clicked,
            face: Direction::Up,
            cursor: [0.5, 1.0, 0.5],
            yaw: 0.0,
            pitch: 0.0,
            sneaking: false,
            held,
        },
        placer: EntityUuid::default(),
        bounds: Aabb::new(
            Vec3::splat(-1000.0).as_dvec3(),
            Vec3::splat(-999.0).as_dvec3(),
        ),
    }
}

pub fn adapt_message(
    counter: u32,
    pos: BlockPos,
    state: BlockStateId,
    listed: PropertySet,
) -> Message<ProbeKinds> {
    message(
        counter,
        MessageBody::Set {
            kind: WriteKind::Adapt { listed },
            pos,
            state,
            flags: BlockUpdateFlags::ALL,
            limit: 512,
        },
    )
}
