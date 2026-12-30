use glam::DVec3;
use mcrs_minecraft_collision_query::NoEntities;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_falling_block::GravityStates;
use std::sync::LazyLock;

use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_behaviour::{BlockFacts, PlaceRequest, WorldKinds, WriteKind};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_block_support::{
    BlockConnections, BlockParts, BlockPlacing, BlockSupport, SupportAndConnections,
};
use mcrs_minecraft_core::{Direction, Rotation};
use mcrs_minecraft_random_tick::{BlockUpdateFlags, GameTick, ShardId, SubTick};
use mcrs_minecraft_registry_fixtures::{corpus, test_registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_simulation::{
    BlockShard, Env, KernelConfig, Message, MessageBody, Phase, PlaceInput, PlaceWrite,
    SectionProperties, SimulatedSections, StepAt, StepOutput, StepState, UpdateRequest,
};
use mcrs_minecraft_simulation_queue::{SemanticOrder, TickQueue};
use mcrs_minecraft_volume::{Access, BlockVolume, BlockVolumeMut, Denied, Unavailable, Volume};
use mcrs_minecraft_volume_paletted::{PalettedSection, PalettedSectionMut, SparseVolume};
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

use super::{P, Props, block_and_props};

const FIXTURE: &str = include_str!("../fixtures/vanilla/connections.txt");

const CASCADE_LIMIT: u16 = 512;

const NON_STRICT: BlockUpdateFlags = BlockUpdateFlags::from_bits_retain(258);

const STRICT: BlockUpdateFlags = BlockUpdateFlags::from_bits_retain(818);

pub(crate) static RULES: LazyLock<(&'static BlockDefinitions, SupportAndConnections)> =
    LazyLock::new(|| {
        let defs: &'static BlockDefinitions = corpus();
        let registries = test_registries();
        (
            defs,
            SupportAndConnections {
                support: BlockSupport::bake(defs, registries).0,
                connections: BlockConnections::bake(defs, registries),
                placing: BlockPlacing::bake(defs),
                parts: BlockParts::bake(defs),
                gravity: GravityStates::default(),
            },
        )
    });

static FACTS: LazyLock<BlockFacts<WorldKinds>> =
    LazyLock::new(|| BlockFacts::bake(RULES.0).expect("the states fit the table"));

struct Host(SparseVolume);

impl Host {
    fn new() -> Self {
        Self::with_top(127)
    }

    fn with_top(top: i32) -> Self {
        let mut volume = SparseVolume::new(BoundingBox {
            min: BlockPos::new(-64, 0, -64),
            max: BlockPos::new(63, top, 63),
        });
        for x in -1..=1 {
            for y in 3..=5 {
                for z in -1..=1 {
                    volume.insert(SectionPos::new(x, y, z), BlockStateId::AIR);
                }
            }
        }
        Self(volume)
    }
}

impl Volume for Host {
    fn bounds(&self) -> BoundingBox {
        self.0.bounds()
    }

    fn access(&self, section: SectionPos) -> Access {
        self.0.access(section)
    }
}

impl BlockVolume for Host {
    type Section<'a> = PalettedSection<'a>;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        self.0.section(at)
    }
}

impl BlockVolumeMut for Host {
    type SectionMut<'a> = PalettedSectionMut<'a>;

    fn section_mut(&mut self, at: SectionPos) -> Result<PalettedSectionMut<'_>, Denied> {
        self.0.section_mut(at)
    }
}

impl SimulatedSections for Host {
    fn properties(&self, _: SectionPos) -> SectionProperties {
        SectionProperties::all()
    }
}

#[derive(Debug)]
enum Op<'a> {
    Set(BlockPos, &'a str, Props<'a>),
    Strict(BlockPos, &'a str),
    Remove(BlockPos),
    Place(BlockPos, &'a str),
    Open,
    Wait(u32),
}

#[derive(Debug)]
enum Check<'a> {
    Is(BlockPos, &'a str, Props<'a>),
    IsNot(BlockPos, &'a str),
}

struct World {
    host: Host,
    shard: BlockShard<WorldKinds>,
    block_ticks: TickQueue<Id<Block>>,
    fluid_ticks: TickQueue<Id<Fluid>>,
    config: KernelConfig,
    now: i64,
    counter: u32,
}

impl Default for World {
    fn default() -> Self {
        Self {
            host: Host::new(),
            shard: BlockShard::new(),
            block_ticks: TickQueue::new(),
            fluid_ticks: TickQueue::new(),
            config: KernelConfig::default(),
            now: 1,
            counter: 0,
        }
    }
}

impl World {
    fn get(&self, pos: BlockPos) -> BlockStateId {
        self.host.0.block(pos).unwrap_or(BlockStateId::AIR)
    }

    fn message(&mut self, body: MessageBody<WorldKinds>) -> Message<WorldKinds> {
        self.counter = self.counter.saturating_add(1);
        Message {
            stamp: SubTick::runtime(GameTick(self.now), self.counter),
            body,
        }
    }

    fn step(&mut self, phase: Phase, inbound: &[Message<WorldKinds>]) {
        let env = Env {
            partition: ShardId(0),
            facts: &FACTS,
            behaviour: &RULES.1,
            policy: &SemanticOrder,
            config: &self.config,
        };
        let mut out = StepOutput::default();
        let stepped = env.step(
            StepState {
                shard: &mut self.shard,
                block_ticks: &mut self.block_ticks,
                fluid_ticks: &mut self.fluid_ticks,
            },
            StepAt {
                now: GameTick(self.now),
                phase,
            },
            &mut self.host,
            inbound,
            &mut out,
        );
        assert!(stepped.is_ok(), "the volume owns each section: {stepped:?}");
    }

    fn set(&mut self, pos: BlockPos, state: BlockStateId, given: &[(&str, &str)]) {
        let mut names = PropertySet::EMPTY;
        let listed = given.iter().fold(state, |current, (name, value)| {
            let entry = RULES
                .0
                .owner(current)
                .unwrap_or_else(|| panic!("no block for {current:?}"));
            names = entry
                .properties
                .index_of(name)
                .and_then(|index| names.with(index))
                .unwrap_or_else(|| panic!("no property {name} on {current:?}"));
            entry
                .with_text(current, name, value)
                .unwrap_or_else(|| panic!("no property {name}={value} on {current:?}"))
        });
        let set = self.message(MessageBody::Set {
            kind: WriteKind::Adapt { listed: names },
            pos,
            state: listed,
            flags: NON_STRICT,
            limit: CASCADE_LIMIT,
        });
        let follow_up = self.message(MessageBody::Update(UpdateRequest::Around {
            source: pos,
            block: FACTS.of(listed).block,
            skip: None,
        }));
        self.step(Phase::Ingress, &[set, follow_up]);
    }

    fn strict(&mut self, pos: BlockPos, state: BlockStateId) {
        let set = self.message(MessageBody::Set {
            kind: WriteKind::Set,
            pos,
            state,
            flags: STRICT,
            limit: CASCADE_LIMIT,
        });
        self.step(Phase::Ingress, &[set]);
    }

    fn place(&mut self, pos: BlockPos, block: &str) -> StepOutput<WorldKinds> {
        self.click(PlaceRequest {
            clicked: pos,
            face: Direction::Up,
            cursor: [0.5, 1.0, 0.5],
            yaw: 180.0,
            pitch: 0.0,
            sneaking: false,
            held: block_state(block),
        })
    }

    fn click(&mut self, request: PlaceRequest) -> StepOutput<WorldKinds> {
        let write = PlaceWrite {
            request,
            placer: EntityUuid::default(),
            bounds: Aabb::new(DVec3::splat(-1000.0), DVec3::splat(-999.0)),
        };
        let env = Env {
            partition: ShardId(0),
            facts: &FACTS,
            behaviour: &RULES.1,
            policy: &SemanticOrder,
            config: &self.config,
        };
        let mut out = StepOutput::default();
        let placed = env.place(
            StepState {
                shard: &mut self.shard,
                block_ticks: &mut self.block_ticks,
                fluid_ticks: &mut self.fluid_ticks,
            },
            GameTick(self.now),
            &mut self.host,
            PlaceInput {
                write: &write,
                entities: &NoEntities,
            },
            &mut out,
        );
        assert!(placed.is_ok(), "the volume owns each section: {placed:?}");
        out
    }

    fn wait(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.now = self.now.saturating_add(1);
            for phase in [Phase::BlockTicks, Phase::FluidTicks, Phase::BlockEvents] {
                self.step(phase, &[]);
            }
        }
    }

    fn run(&mut self, op: &Op) {
        match op {
            Op::Set(pos, block, props) => self.set(*pos, block_state(block), props),
            Op::Strict(pos, text) => self.strict(*pos, super::state(RULES.0, text)),
            Op::Remove(pos) => self.set(*pos, BlockStateId::AIR, &[]),
            Op::Place(pos, block) => {
                self.place(*pos, block);
            }
            Op::Open => {}
            Op::Wait(ticks) => self.wait(*ticks),
        }
    }

    fn holds(&self, check: &Check) -> bool {
        match check {
            Check::Is(pos, block, props) => {
                let state = self.get(*pos);
                RULES.0.owner(state).is_some_and(|entry| {
                    entry.identifier.path() == *block
                        && props.iter().all(|(name, value)| {
                            entry
                                .value_of(state, name)
                                .is_some_and(|actual| actual.renders_to(value))
                        })
                })
            }
            Check::IsNot(pos, block) => RULES
                .0
                .owner(self.get(*pos))
                .is_none_or(|entry| entry.identifier.path() != *block),
        }
    }
}

fn block_state(name: &str) -> BlockStateId {
    super::state(RULES.0, name)
}

fn offset(text: &str) -> BlockPos {
    if text == "P" {
        return P;
    }
    text.split('+').fold(P, |pos, term| {
        let (letter, count) = term
            .split_at_checked(1)
            .unwrap_or_else(|| panic!("empty term in offset {text}"));
        let direction = match letter {
            "E" => Direction::East,
            "W" => Direction::West,
            "S" => Direction::South,
            "N" => Direction::North,
            "U" => Direction::Up,
            "D" => Direction::Down,
            other => panic!("unknown direction {other} in offset {text}"),
        };
        let count: i32 = if count.is_empty() {
            1
        } else {
            count
                .parse()
                .unwrap_or_else(|_| panic!("bad count in offset {text}"))
        };
        pos + direction.normal() * count
    })
}

fn parse_op(text: &str) -> Op<'_> {
    let mut words = text.splitn(3, ' ');
    let verb = words.next().unwrap_or_default();
    let at = words.next().unwrap_or_default();
    let rest = words.next().unwrap_or_default();
    match verb {
        "init" => Op::Set(offset(at), rest, Vec::new()),
        "set" => {
            let (block, props) =
                block_and_props(rest).unwrap_or_else(|| panic!("malformed block state {rest:?}"));
            Op::Set(offset(at), block, props)
        }
        "strict" => Op::Strict(offset(at), rest),
        "remove" => Op::Remove(offset(at)),
        "place" => Op::Place(offset(at), rest),
        "open" => Op::Open,
        "wait" => Op::Wait(
            at.parse()
                .unwrap_or_else(|_| panic!("bad tick count in {text}")),
        ),
        other => panic!("unknown op {other} in {text}"),
    }
}

fn parse_checks(text: &str) -> Vec<Check<'_>> {
    if text == "-" {
        return Vec::new();
    }
    text.split("; ")
        .map(|item| {
            if let Some((at, block)) = item.split_once("!=") {
                Check::IsNot(offset(at), block)
            } else {
                let (at, rest) = item
                    .split_once('=')
                    .unwrap_or_else(|| panic!("bad expectation {item}"));
                let (block, props) = block_and_props(rest)
                    .unwrap_or_else(|| panic!("malformed block state {rest:?}"));
                Check::Is(offset(at), block, props)
            }
        })
        .collect()
}

#[test]
fn vanilla_connections_fixture_matches_specification() {
    let (mut steps, mut items, mut voids) = (0, 0, 0);
    let mut cases: Vec<&str> = Vec::new();
    let mut labels: Vec<&str> = Vec::new();
    let mut world = World::default();
    let mut failures = Vec::new();
    for (index, line) in FIXTURE.lines().enumerate() {
        if line.starts_with("#INVALID") || line.starts_with("#UNSTABLE") {
            voids += 1;
            let label = line
                .split(" | ")
                .next()
                .and_then(|head| head.rsplit_once(") "))
                .map(|(_, label)| label)
                .filter(|label| !label.contains(' '));
            labels.extend(label);
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut columns = line.splitn(3, " | ");
        let (Some(case), Some(op), Some(expect)) = (columns.next(), columns.next(), columns.next())
        else {
            panic!("line {}: not a row: {line}", index + 1);
        };
        if cases.last() != Some(&case) {
            cases.push(case);
            labels.push(case);
            world = World::default();
        }
        world.run(&parse_op(op));
        let checks = parse_checks(expect);
        steps += 1;
        items += checks.len();
        for check in checks.iter().filter(|check| !world.holds(check)) {
            failures.push(format!("line {}: {case} | {op}: {check:?}", index + 1));
        }
    }
    labels.sort_unstable();
    labels.dedup();
    assert_eq!((steps, items, labels.len(), voids), (3100, 2054, 975, 182));
    assert!(
        failures.is_empty(),
        "{} rows diverge:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

const LOOKS: [Rotation; 4] = [
    Rotation::None,
    Rotation::Clockwise90,
    Rotation::Clockwise180,
    Rotation::Counterclockwise90,
];

struct Turned<'a> {
    base: BlockStateId,
    given: Props<'a>,
}

impl<'a> Turned<'a> {
    fn new(text: &'a str, turn: Rotation) -> Self {
        let (name, mut given) =
            block_and_props(text).unwrap_or_else(|| panic!("malformed block state {text:?}"));
        if name.ends_with("chest") {
            let facing = given
                .iter()
                .position(|(property, _)| *property == "facing")
                .map_or("north", |index| given.remove(index).1);
            let facing = Direction::from_name(facing).unwrap_or_else(|| panic!("{facing}"));
            given.push(("facing", turn.rotate(facing).name()));
        }
        Self {
            base: block_state(name),
            given,
        }
    }

    fn state(&self) -> BlockStateId {
        self.given
            .iter()
            .fold(self.base, |state, (property, value)| {
                RULES
                    .0
                    .owner(state)
                    .and_then(|entry| entry.with_text(state, property, value))
                    .unwrap_or_else(|| panic!("no property {property}={value} on {state:?}"))
            })
    }
}

fn pair_of(chest: &str, turn: Rotation) -> World {
    let mut world = World::default();
    world.strict(P, Turned::new(chest, turn).state());
    let other = chest.replace("type=left", "type=right");
    if other != chest {
        let east = P + turn.rotate(Direction::East).normal();
        world.strict(east, Turned::new(&other, turn).state());
    }
    world
}

#[test]
fn chp_upd_001_to_004_a_set_at_the_partner_position() {
    #[rustfmt::skip]
    let rows = [
        ("chest[type=left,waterlogged=true]", "air", "chest[type=single,waterlogged=true]", "air"),
        ("chest[type=left,waterlogged=true]", "stone", "chest[type=single,waterlogged=true]", "stone"),
        ("chest[type=left,waterlogged=true]", "ender_chest", "chest[type=single,waterlogged=true]", "ender_chest"),
        ("chest[type=left]", "trapped_chest[type=right]", "chest[type=single]", "trapped_chest[type=single]"),
        ("chest[type=left]", "chest[type=single]", "chest[type=left]", "chest[type=single]"),
        ("chest[type=left]", "chest[facing=south,type=single]", "chest[type=left]", "chest[facing=south,type=single]"),
        ("chest[type=left]", "chest[type=left]", "chest[type=left]", "chest[type=left]"),
        ("chest[type=left]", "chest[type=right,waterlogged=true]", "chest[type=left]", "chest[type=right,waterlogged=true]"),
        ("chest[type=single,waterlogged=true]", "chest[type=right]", "chest[type=left,waterlogged=true]", "chest[type=right]"),
        ("chest[type=single]", "chest[type=left]", "chest[type=single]", "chest[type=left]"),
        ("chest[type=single]", "chest[type=single]", "chest[type=single]", "chest[type=single]"),
        ("chest[type=single]", "trapped_chest[type=right]", "chest[type=single]", "trapped_chest[type=right]"),
        ("copper_chest[type=left]", "exposed_copper_chest[facing=south,type=single]", "exposed_copper_chest[type=left]", "exposed_copper_chest[facing=south,type=single]"),
        ("copper_chest[type=left]", "chest[type=right]", "copper_chest[type=single]", "chest[type=single]"),
        ("copper_chest[type=single]", "exposed_copper_chest[type=single]", "copper_chest[type=single]", "exposed_copper_chest[type=single]"),
    ];
    for turn in LOOKS {
        for (chest, new, expected, neighbour) in rows {
            let mut world = pair_of(chest, turn);
            let east = P + turn.rotate(Direction::East).normal();
            let set = Turned::new(new, turn);
            world.set(east, set.base, &set.given);
            assert_eq!(
                [world.get(P), world.get(east)],
                [expected, neighbour].map(|text| Turned::new(text, turn).state()),
                "{chest} next to {new}, {turn:?}"
            );
        }
    }
}

#[test]
fn chp_upd_004_a_change_at_another_side() {
    let around = [
        (Direction::West, "stone"),
        (Direction::North, "stone"),
        (Direction::South, "stone"),
        (Direction::Up, "stone"),
        (Direction::Down, "dirt"),
    ];
    let rows: [(&str, bool, &[(Direction, &str)]); 4] = [
        ("chest[type=left]", true, &around),
        (
            "chest[type=left]",
            true,
            &[(Direction::West, "chest[type=left]")],
        ),
        ("chest[type=left]", false, &[(Direction::West, "stone")]),
        (
            "copper_chest[type=left]",
            true,
            &[(Direction::West, "exposed_copper_chest[type=single]")],
        ),
    ];
    for turn in LOOKS {
        for (chest, paired, changes) in rows {
            let mut world = pair_of(chest, turn);
            if !paired {
                let east = P + turn.rotate(Direction::East).normal();
                world.strict(east, BlockStateId::AIR);
            }
            for &(side, new) in changes {
                let set = Turned::new(new, turn);
                world.set(P + turn.rotate(side).normal(), set.base, &set.given);
            }
            assert_eq!(
                world.get(P),
                Turned::new(chest, turn).state(),
                "{chest} after {changes:?}, {turn:?}"
            );
        }
    }
}

#[test]
fn chp_upd_005_a_set_calculates_the_state_of_a_chest() {
    #[rustfmt::skip]
    let rows = [
        ("chest", "chest", "chest[type=left]", "chest[type=right]"),
        ("chest", "chest[type=single]", "chest[type=single]", "chest[type=right]"),
        ("exposed_copper_chest", "waxed_oxidized_copper_chest", "exposed_copper_chest[type=left]", "exposed_copper_chest[type=right]"),
        ("copper_chest", "oxidized_copper_chest[type=left]", "copper_chest[type=left]", "copper_chest[type=right]"),
    ];
    for turn in LOOKS {
        let east = P + turn.rotate(Direction::East).normal();
        for (neighbour, placed, expected, neighbour_after) in rows {
            let mut world = World::default();
            let half = format!("{neighbour}[type=right]");
            world.strict(east, Turned::new(&half, turn).state());
            let set = Turned::new(placed, turn);
            world.set(P, set.base, &set.given);
            assert_eq!(
                [world.get(P), world.get(east)],
                [expected, neighbour_after].map(|text| Turned::new(text, turn).state()),
                "{placed} next to {neighbour}, {turn:?}"
            );
        }
    }
    for (turn, expected) in [
        (Rotation::None, "chest[type=right]"),
        (Rotation::Clockwise180, "chest[type=left]"),
    ] {
        let mut world = World::default();
        for (side, half) in [
            (Direction::East, "chest[type=right]"),
            (Direction::West, "chest[type=left]"),
        ] {
            let pos = P + turn.rotate(side).normal();
            world.strict(pos, Turned::new(half, turn).state());
        }
        let set = Turned::new("chest", turn);
        world.set(P, set.base, &set.given);
        assert_eq!(
            world.get(P),
            Turned::new(expected, turn).state(),
            "the west side is first, {turn:?}"
        );
    }
}

type Cells<'a> = &'a [(&'a [Direction], &'a str)];

struct ChestClick<'a> {
    blocks: Cells<'a>,
    clicked: &'a [Direction],
    face: Direction,
    sneaking: bool,
    after: Cells<'a>,
}

fn turned_pos(path: &[Direction], turn: Rotation) -> BlockPos {
    path.iter()
        .fold(P, |pos, &side| pos + turn.rotate(side).normal())
}

fn check_chest_click(case: &ChestClick, held: &str) {
    for (turn, yaw) in LOOKS.into_iter().zip([0.0, 90.0, 180.0, 270.0]) {
        let mut world = World::default();
        for &(path, text) in case.blocks {
            world.strict(turned_pos(path, turn), Turned::new(text, turn).state());
        }
        world.click(PlaceRequest {
            clicked: turned_pos(case.clicked, turn),
            face: turn.rotate(case.face),
            cursor: [0.5, 0.5, 0.5],
            yaw,
            pitch: 0.0,
            sneaking: case.sneaking,
            held: block_state(held),
        });
        for &(path, text) in case.after {
            assert_eq!(
                world.get(turned_pos(path, turn)),
                Turned::new(text, turn).state(),
                "{held} on {:?} at {path:?}, {turn:?}",
                case.blocks
            );
        }
    }
}

#[test]
fn chp_plc_001_a_placer_who_does_not_sneak() {
    const E: &[Direction] = &[Direction::East];
    const W: &[Direction] = &[Direction::West];
    const EE: &[Direction] = &[Direction::East, Direction::East];
    #[rustfmt::skip]
    let rows: [(Cells, [&str; 3]); 9] = [
        (&[(E, "chest")], ["chest[type=left]", "chest[type=right]", "air"]),
        (&[(W, "chest")], ["chest[type=right]", "air", "chest[type=left]"]),
        (&[(E, "chest"), (W, "chest")], ["chest[type=left]", "chest[type=right]", "chest"]),
        (&[(E, "chest[facing=south]")], ["chest", "chest[facing=south]", "air"]),
        (&[(E, "chest[facing=east]"), (W, "chest")], ["chest[type=right]", "chest[facing=east]", "chest[type=left]"]),
        (&[(E, "chest[type=left]"), (EE, "chest[type=right]")], ["chest", "chest[type=left]", "air"]),
        (&[(E, "chest[type=right]")], ["chest", "chest[type=right]", "air"]),
        (&[(E, "trapped_chest")], ["chest", "trapped_chest", "air"]),
        (&[(E, "ender_chest")], ["chest", "ender_chest", "air"]),
    ];
    for (blocks, [new, east, west]) in rows {
        let case = ChestClick {
            blocks,
            clicked: &[],
            face: Direction::Up,
            sneaking: false,
            after: &[(&[], new), (E, east), (W, west)],
        };
        check_chest_click(&case, "chest");
    }
}

#[test]
fn chp_plc_002_a_placer_who_sneaks_joins_only_the_clicked_chest() {
    const E: &[Direction] = &[Direction::East];
    const W: &[Direction] = &[Direction::West];
    const S: &[Direction] = &[Direction::South];
    const U: &[Direction] = &[Direction::Up];
    const D: &[Direction] = &[Direction::Down];
    let beside = |side: &'static [Direction], old, new, after| {
        let face = match side {
            E => Direction::West,
            _ => Direction::North,
        };
        (side, face, old, new, after)
    };
    let rows = [
        beside(E, "chest", "chest[type=left]", "chest[type=right]"),
        beside(
            E,
            "chest[facing=south]",
            "chest[facing=south,type=right]",
            "chest[facing=south,type=left]",
        ),
        beside(E, "chest[facing=east]", "chest", "chest[facing=east]"),
        beside(E, "chest[facing=west]", "chest", "chest[facing=west]"),
        beside(
            S,
            "chest[facing=east]",
            "chest[facing=east,type=left]",
            "chest[facing=east,type=right]",
        ),
        beside(
            S,
            "chest[facing=west]",
            "chest[facing=west,type=right]",
            "chest[facing=west,type=left]",
        ),
        beside(S, "chest", "chest", "chest"),
        beside(S, "chest[facing=south]", "chest", "chest[facing=south]"),
        beside(E, "chest[type=left]", "chest", "chest[type=left]"),
        beside(E, "trapped_chest", "chest", "trapped_chest"),
    ];
    for (side, face, old, new, after) in rows {
        let case = ChestClick {
            blocks: &[(side, old)],
            clicked: side,
            face,
            sneaking: true,
            after: &[(&[], new), (side, after)],
        };
        check_chest_click(&case, "chest");
    }
    let grass = [(D, "dirt"), (&[], "short_grass")];
    #[rustfmt::skip]
    let cases: [(Cells, &[Direction], Direction, Cells); 6] = [
        (&[(D, "stone"), (E, "chest")], D, Direction::Up, &[(&[], "chest"), (E, "chest")]),
        (&[(D, "chest"), (E, "chest")], D, Direction::Up, &[(&[], "chest"), (E, "chest"), (D, "chest")]),
        (&[(U, "chest"), (E, "chest")], U, Direction::Down, &[(&[], "chest"), (E, "chest"), (U, "chest")]),
        (&[(E, "stone"), (W, "chest")], E, Direction::West, &[(&[], "chest"), (W, "chest")]),
        (&[grass[0], grass[1], (E, "chest[facing=south]")], &[], Direction::West, &[(&[], "chest[facing=south,type=right]"), (E, "chest[facing=south,type=left]")]),
        (&[grass[0], grass[1], (W, "chest")], &[], Direction::West, &[(&[], "chest"), (W, "chest")]),
    ];
    for (blocks, clicked, face, after) in cases {
        let case = ChestClick {
            blocks,
            clicked,
            face,
            sneaking: true,
            after,
        };
        check_chest_click(&case, "chest");
    }
}

#[test]
fn chp_plc_003_a_copper_pair_takes_the_lower_stage_and_shared_wax() {
    const E: &[Direction] = &[Direction::East];
    let name = |stage: usize, waxed: bool| {
        let wax = if waxed { "waxed_" } else { "" };
        let age = ["", "exposed_", "weathered_", "oxidized_"][stage];
        format!("{wax}{age}copper_chest")
    };
    let copper = || (0..4).flat_map(|stage| [(stage, false), (stage, true)]);
    for (held_stage, held_wax) in copper() {
        for (old_stage, old_wax) in copper() {
            let held = name(held_stage, held_wax);
            let old = name(old_stage, old_wax);
            let both = name(held_stage.min(old_stage), held_wax && old_wax);
            let left = format!("{both}[type=left]");
            let right = format!("{both}[type=right]");
            for sneaking in [false, true] {
                let case = ChestClick {
                    blocks: &[(E, &old)],
                    clicked: if sneaking { E } else { &[] },
                    face: if sneaking {
                        Direction::West
                    } else {
                        Direction::Up
                    },
                    sneaking,
                    after: &[(&[], &left), (E, &right)],
                };
                check_chest_click(&case, &held);
            }
        }
    }
}

#[test]
fn gate_reads_both_sides_when_the_first_holds_a_wall() {
    let (defs, rules) = &*RULES;
    let wall = super::state(defs, "cobblestone_wall");
    for facing in ["north", "east"] {
        let gate = super::state(defs, &format!("oak_fence_gate[facing={facing}]"));
        let result = rules.connections.adapt(gate, P, PropertySet::EMPTY, |pos| {
            if pos == P + Direction::West.normal() || pos == P + Direction::North.normal() {
                Ok(wall)
            } else {
                Err(Unavailable::Unloaded)
            }
        });
        assert_eq!(result, Err(Unavailable::Unloaded), "facing {facing}");
    }
}

#[test]
fn plc_prt_001_to_003_the_whole_pair_or_neither_part() {
    let up = Direction::Up.normal();
    for (block, base, first, second, direction) in [
        (
            "oak_door",
            "stone",
            "oak_door[half=lower]",
            "oak_door[half=upper]",
            Direction::Up,
        ),
        (
            "iron_door",
            "stone",
            "iron_door[half=lower]",
            "iron_door[half=upper]",
            Direction::Up,
        ),
        (
            "red_bed",
            "stone",
            "red_bed[part=foot]",
            "red_bed[part=head]",
            Direction::North,
        ),
        (
            "tall_grass",
            "dirt",
            "tall_grass[half=lower]",
            "tall_grass[half=upper]",
            Direction::Up,
        ),
        (
            "sunflower",
            "dirt",
            "sunflower[half=lower]",
            "sunflower[half=upper]",
            Direction::Up,
        ),
        (
            "large_fern",
            "dirt",
            "large_fern[half=lower]",
            "large_fern[half=upper]",
            Direction::Up,
        ),
    ] {
        let mut world = World::default();
        let other = P + direction.normal();
        world.strict(P - up, block_state(base));
        world.strict(other, block_state("stone"));
        world.place(P - up, block);
        assert_eq!(
            [world.get(P), world.get(other)],
            [BlockStateId::AIR, block_state("stone")],
            "{block}"
        );
        world.strict(other, BlockStateId::AIR);
        world.place(P - up, block);
        assert_eq!(
            [world.get(P), world.get(other)],
            [block_state(first), block_state(second)],
            "{block}"
        );
    }
}

#[test]
fn plc_lod_001_an_unloaded_head_leaves_no_foot() {
    let mut world = World::default();
    let foot = BlockPos::new(0, 64, -16);
    let base = foot - Direction::Up.normal();
    world.strict(base, block_state("stone"));
    world.place(base, "red_bed");
    assert_eq!(world.get(foot), BlockStateId::AIR);
}

#[test]
fn plc_lod_001_a_door_above_the_build_limit_changes_nothing() {
    let mut world = World {
        host: Host::with_top(95),
        ..World::default()
    };
    let base = BlockPos::new(0, 94, 0);
    let lower = base + Direction::Up.normal();
    let stone = block_state("stone");
    world.strict(base, stone);
    let out = world.place(base, "oak_door");
    assert_eq!(
        out.report.first_refusal,
        Some(mcrs_minecraft_block_behaviour::WriteRefusal::OutsideWorld)
    );
    assert!(out.writes.is_empty());
    assert_eq!(
        [world.get(base), world.get(lower)],
        [stone, BlockStateId::AIR]
    );
}
