use mcrs_minecraft_block::block_schema::{PropertySet, PropertyValue};
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry, ShapeId};
use mcrs_minecraft_block::placement_filter::FaceTest;
use mcrs_minecraft_block::side_height::SideHeight;
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, OtherPart, PlaceRequest, Placement, StepBlocks, StepSchedule, StepUpdates,
    StepWrites, WorldKinds, WriteRefusal,
};
use mcrs_minecraft_block_key::{block_keys::Block, block_tag_keys as tags};
use mcrs_minecraft_core::{Axis, Direction, direction::DirectionSet};
use mcrs_minecraft_falling_block::GravityStates;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_scheduled_tick::TickUrgency;
use mcrs_minecraft_volume::Unavailable;
use mcrs_voxel::{BlockPos, BlockStateId, StateTable};
use std::collections::BTreeMap;

use crate::block_support::BlockSupport;
use crate::chests::Chests;
use crate::face_test::{self, Rect};
use crate::parts::BlockParts;
use crate::placing::{BlockPlacing, Spot};

const LID_REGIONS: [Rect; 5] = [
    [7.0, 7.0, 9.0, 9.0],
    [7.0, 0.0, 9.0, 9.0],
    [7.0, 7.0, 16.0, 9.0],
    [7.0, 7.0, 9.0, 16.0],
    [0.0, 7.0, 9.0, 9.0],
];
const EXCEPTED: [Block; 5] = [
    Block::Barrier,
    Block::CarvedPumpkin,
    Block::JackOLantern,
    Block::Melon,
    Block::Pumpkin,
];
const LID_SHIFT: u32 = 4;

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct Bits: u32 {
        const FACE_NORTH = 1 << 0;
        const FACE_EAST = 1 << 1;
        const FACE_SOUTH = 1 << 2;
        const FACE_WEST = 1 << 3;
        const LID_POST = 1 << 4;
        const POST_OVR = 1 << 9;
        const WOOD_FENCE = 1 << 10;
        const OTHER_FENCE = 1 << 11;
        const PANE = 1 << 12;
        const BARS = 1 << 13;
        const WALL = 1 << 14;
        const GATE_X = 1 << 15;
        const GATE_Z = 1 << 16;
        const EXCEPT = 1 << 17;
        const FENCE = 1 << 18;
        const GATE = 1 << 19;
        const SIDE_OVR = 1 << 20;
        const WALL_UP = 1 << 21;
    }
}

const TAG_BITS: [(TagKey<'static, Block>, Bits); 9] = [
    (tags::FENCES, Bits::FENCE),
    (tags::WOODEN_FENCES, Bits::WOOD_FENCE),
    (tags::FENCE_GATES, Bits::GATE),
    (tags::WALLS, Bits::WALL),
    (tags::BARS, Bits::BARS),
    (tags::WALL_POST_OVERRIDE, Bits::POST_OVR),
    (tags::WALL_SIDE_SHAPE_OVERRIDE, Bits::SIDE_OVR),
    (tags::SHULKER_BOXES, Bits::EXCEPT),
    (tags::LEAVES, Bits::EXCEPT),
];
const WALL_RADIX: u8 = 3;
const WALL_SIDES_TOTAL: u8 = 81;
const WALL_STATES: u8 = WALL_SIDES_TOTAL * 2;
const POW3: [u8; 4] = [1, 3, 9, 27];
const LINE_NS: u8 = 0b0101;
const LINE_EW: u8 = 0b1010;
const LINE_ALL: u8 = 0b1111;

impl Bits {
    fn face_full(self, side: Direction) -> bool {
        match side.opposite() {
            Direction::North => self.contains(Bits::FACE_NORTH),
            Direction::East => self.contains(Bits::FACE_EAST),
            Direction::South => self.contains(Bits::FACE_SOUTH),
            Direction::West => self.contains(Bits::FACE_WEST),
            Direction::Up | Direction::Down => false,
        }
    }

    fn lid_arm(self, side_idx: usize) -> bool {
        self.bits() & (1 << (LID_SHIFT + 1 + side_idx as u32)) != 0
    }

    fn gate_across(self, side: Direction) -> bool {
        match side.axis() {
            Axis::X => self.contains(Bits::GATE_Z),
            Axis::Z => self.contains(Bits::GATE_X),
            Axis::Y => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubjectKind {
    WoodenFence,
    OtherFence,
    PaneOrBars,
    Wall,
    GateX,
    GateZ,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kit {
    kind: SubjectKind,
    sides: [PropertySet; 4],
    extra: PropertySet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StateSubject {
    kit: u16,
    value: u8,
    table: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Subject {
    kit: Kit,
    value: u8,
    table: u16,
    state: BlockStateId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Interned {
    kit: u16,
    value: u8,
    offset: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Baked {
    kit: Kit,
    value: u8,
    offset: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportAndConnections {
    pub support: BlockSupport,
    pub connections: BlockConnections,
    pub placing: BlockPlacing,
    pub parts: BlockParts,
    pub gravity: GravityStates,
}

const FALL_DELAY: i32 = 2;

impl SupportAndConnections {
    fn schedule_fall<W: StepSchedule<WorldKinds>>(
        &self,
        world: &mut W,
        at: BlockPos,
        state: BlockStateId,
    ) {
        if let Some(block) = self.gravity.gravity_block(state) {
            world.schedule_block_tick(at, block, FALL_DELAY, TickUrgency::Normal);
        }
    }
}

impl BlockBehaviour<WorldKinds> for SupportAndConnections {
    fn block_tick<
        W: StepBlocks + StepWrites + StepSchedule<WorldKinds> + StepUpdates<WorldKinds>,
    >(
        &self,
        world: &mut W,
        at: BlockPos,
        state: BlockStateId,
    ) {
        if world
            .state(at + Direction::Down.normal())
            .is_ok_and(|below| self.gravity.falls(state, below))
        {
            world.start_fall(at, state);
        }
    }

    fn placed<W: StepBlocks + StepWrites + StepSchedule<WorldKinds> + StepUpdates<WorldKinds>>(
        &self,
        world: &mut W,
        at: BlockPos,
        new: BlockStateId,
        _old: BlockStateId,
        _moved_by_piston: bool,
    ) {
        self.schedule_fall(world, at, new);
    }

    fn place(
        &self,
        request: &PlaceRequest,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<Placement, WriteRefusal> {
        let unloaded = |_| WriteRefusal::Unloaded;
        let placing = &self.placing;
        let held = placing
            .held_block(request.held)
            .ok_or(WriteRefusal::NotPlaceable)?;
        let clicked = read(request.clicked).map_err(unloaded)?;
        let (target, replaced) = if placing.replaceable(clicked, held, Spot::Clicked) {
            (request.clicked, clicked)
        } else {
            let adjacent = request.clicked + request.face.normal();
            (adjacent, read(adjacent).map_err(unloaded)?)
        };
        if !placing.replaceable(replaced, held, Spot::Adjacent) {
            return Err(WriteRefusal::NotPlaceable);
        }
        let chests = &self.connections.chests;
        let placement = placing.placement(held, request, target, replaced, chests, &mut read)?;
        let state = self
            .connections
            .adapt(placement.state, target, PropertySet::EMPTY, &mut read)
            .map_err(unloaded)?;
        let stays = self
            .support
            .can_stay(state, target, |pos| {
                if pos == target { Ok(state) } else { read(pos) }
            })
            .map_err(unloaded)?;
        if stays {
            Ok(Placement { state, ..placement })
        } else {
            Err(WriteRefusal::Unsupported)
        }
    }

    fn other_part(
        &self,
        at: BlockPos,
        state: BlockStateId,
        read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Option<OtherPart> {
        self.parts.other(at, state, read)
    }

    fn adapt_state(
        &self,
        state: BlockStateId,
        at: BlockPos,
        listed: PropertySet,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<BlockStateId, Unavailable> {
        match self
            .connections
            .chests
            .adapt(state, at, listed, &mut read)?
        {
            Some(chest) => Ok(chest),
            None => self.connections.adapt(state, at, listed, read),
        }
    }

    fn update_shape<W: StepBlocks + StepSchedule<WorldKinds>>(
        &self,
        world: &mut W,
        at: BlockPos,
        state: BlockStateId,
        from: Direction,
        neighbour: BlockPos,
        neighbour_state: BlockStateId,
    ) -> BlockStateId {
        self.schedule_fall(world, at, state);
        let next = self
            .support
            .update_shape(world, at, state, from, neighbour, neighbour_state);
        if next != state {
            next
        } else {
            self.connections
                .apply_update(state, at, from, neighbour, neighbour_state, |pos| {
                    world.state(pos)
                })
                .unwrap_or(state)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockConnections {
    chests: Chests,
    neighbours: StateTable<Bits>,
    subjects: StateTable<Option<StateSubject>>,
    kits: Vec<Kit>,
    tables: Box<[Box<[i32]>]>,
}

impl BlockConnections {
    pub fn bake(definitions: &BlockDefinitions, registries: &Registries) -> Self {
        let block_bits = bake_block_bits(definitions, registries);
        let count = definitions.state_count();
        let mut neighbours = vec![Bits::empty(); count];
        let mut subjects: Vec<Option<Interned>> = vec![None; count];
        let mut shapes = ShapeMasks::default();
        let mut states = Vec::new();
        let mut kits = Vec::new();
        let mut offsets = vec![None; count];

        for entry in definitions.blocks() {
            let Some(id) = definitions.block_index(entry.default_state_id) else {
                continue;
            };
            let flags = normalize_block_flags(
                block_bits
                    .get(usize::from(id.number()))
                    .copied()
                    .unwrap_or_default(),
            );
            for off in 0..entry.state_count {
                let Some(state) = entry.state_at(off) else {
                    continue;
                };
                let neighbour = bake_neighbour(definitions, entry, state, flags, &mut shapes);
                if let Some(slot) = neighbours.get_mut(state.index()) {
                    *slot = neighbour;
                }
                if let (Some(subject), Some(slot)) = (
                    bake_subject(entry, state, flags, neighbour, &mut states, &mut offsets),
                    subjects.get_mut(state.index()),
                ) {
                    *slot = intern_kit(&mut kits, subject);
                }
            }
        }
        let neighbours = StateTable::from_rows(neighbours, Bits::bits).unwrap_or_default();
        let mut known = BTreeMap::new();
        let mut tables = Vec::new();
        let subjects = subjects.into_iter().map(|subject: Option<Interned>| {
            let subject = subject?;
            let kind = kits.get(usize::from(subject.kit))?.kind;
            Some(StateSubject {
                kit: subject.kit,
                value: subject.value,
                table: delta_table(&states, subject.offset, kind, &mut known, &mut tables)?,
            })
        });
        let subjects = StateTable::from_rows(subjects, |subject| {
            subject.map(|subject| (subject.kit, subject.value, subject.table))
        })
        .unwrap_or_default();
        Self {
            chests: Chests::bake(definitions, registries),
            neighbours,
            subjects,
            kits,
            tables: tables.into_boxed_slice(),
        }
    }

    pub fn adapt(
        &self,
        state: BlockStateId,
        at: BlockPos,
        listed: PropertySet,
        read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<BlockStateId, Unavailable> {
        let Some(subject) = self.subject(state) else {
            return Ok(state);
        };
        let code = self.eval_code(subject, at, DirectionSet::default(), read)?;
        let code = keep_listed(subject, code, listed);
        Ok(self.lookup(subject, code).unwrap_or(state))
    }

    fn apply_update(
        &self,
        state: BlockStateId,
        at: BlockPos,
        from: Direction,
        neighbour_pos: BlockPos,
        neighbour_state: BlockStateId,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Option<BlockStateId> {
        if let Some(next) = self.chests.update(state, from, neighbour_state) {
            return Some(next);
        }
        let subject = self.subject(state)?;
        let mut kept = DirectionSet::all();
        match subject.kit.kind {
            SubjectKind::Wall if from != Direction::Down => kept.remove(from),
            SubjectKind::GateX if from.axis() == Axis::Z => {}
            SubjectKind::GateZ if from.axis() == Axis::X => {}
            SubjectKind::WoodenFence | SubjectKind::OtherFence | SubjectKind::PaneOrBars
                if !from.is_vertical() =>
            {
                kept.remove(from);
            }
            _ => return Some(state),
        }
        let code = self
            .eval_code(subject, at, kept, |pos| {
                if pos == neighbour_pos {
                    Ok(neighbour_state)
                } else {
                    read(pos)
                }
            })
            .ok()?;
        self.lookup(subject, code)
    }

    fn eval_code(
        &self,
        subject: Subject,
        at: BlockPos,
        kept: DirectionSet,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<u8, Unavailable> {
        let mut failed = None;
        let mut neighbour = |pos: BlockPos| match read(pos) {
            Ok(state) => self.neighbour(state),
            Err(error) => {
                failed.get_or_insert(error);
                Bits::default()
            }
        };
        let kind = subject.kit.kind;
        let code = match kind {
            SubjectKind::WoodenFence | SubjectKind::OtherFence | SubjectKind::PaneOrBars => {
                let mut mask = subject.value;
                for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                    if !kept.contains(dir) {
                        let bit = 1u8 << i;
                        let n = neighbour(at + dir.normal());
                        mask = if connects(kind, n, dir) {
                            mask | bit
                        } else {
                            mask & !bit
                        };
                    }
                }
                mask
            }
            SubjectKind::Wall => {
                let above = neighbour(at + Direction::Up.normal());
                let mut code = subject.value;
                for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                    if !kept.contains(dir) {
                        let n = neighbour(at + dir.normal());
                        let height = if connects(kind, n, dir) {
                            SideHeight::Low
                        } else {
                            SideHeight::None
                        };
                        code = set_wall_side(code, i, height);
                    }
                }
                for i in 0..4 {
                    if wall_side(code, i) != SideHeight::None {
                        code = set_wall_side(code, i, wall_height(above, i));
                    }
                }
                set_wall_up(code, wall_up(code, above))
            }
            SubjectKind::GateX | SubjectKind::GateZ => {
                let sides = if matches!(kind, SubjectKind::GateZ) {
                    [Direction::West, Direction::East]
                } else {
                    [Direction::North, Direction::South]
                };
                let [first, second] =
                    sides.map(|dir| neighbour(at + dir.normal()).contains(Bits::WALL));
                u8::from(first || second)
            }
        };
        if let Some(error) = failed {
            return Err(error);
        }
        Ok(code)
    }

    fn subject(&self, state: BlockStateId) -> Option<Subject> {
        let row = self.subjects.get(state).copied().flatten()?;
        Some(Subject {
            kit: *self.kits.get(usize::from(row.kit))?,
            value: row.value,
            table: row.table,
            state,
        })
    }

    fn neighbour(&self, state: BlockStateId) -> Bits {
        self.neighbours.get(state).copied().unwrap_or_default()
    }

    fn lookup(&self, subject: Subject, code: u8) -> Option<BlockStateId> {
        let table = self.tables.get(usize::from(subject.table))?;
        let number = i32::from(subject.state.number()) - table.get(usize::from(subject.value))?
            + table.get(usize::from(code))?;
        BlockStateId::checked(u16::try_from(number).ok()?, self.subjects.len())
    }
}

fn bake_block_bits(definitions: &BlockDefinitions, registries: &Registries) -> Vec<Bits> {
    let mut bits = vec![Bits::empty(); definitions.blocks().len()];
    if let Some(block_tags) = registries.tags::<Block>() {
        for (key, flag) in TAG_BITS {
            if let Some(id) = block_tags.id(key) {
                for block in block_tags.members(id) {
                    if let Some(slot) = bits.get_mut(usize::from(block.number())) {
                        slot.insert(flag);
                    }
                }
            }
        }
    }
    for block in &EXCEPTED {
        if let Some(slot) = bits.get_mut(usize::from(block.id().number())) {
            slot.insert(Bits::EXCEPT);
        }
    }
    for (slot, entry) in bits.iter_mut().zip(definitions.blocks()) {
        if !slot.intersects(Bits::FENCE | Bits::BARS | Bits::WALL) && is_pane_shaped(entry) {
            slot.insert(Bits::PANE);
        }
    }
    bits
}

fn is_pane_shaped(entry: &BlockEntry) -> bool {
    const PANE_PROPERTIES: [&str; 5] = ["north", "east", "south", "west", "waterlogged"];
    entry.properties.0.len() == PANE_PROPERTIES.len()
        && PANE_PROPERTIES
            .iter()
            .all(|name| entry.properties.index_of(name).is_some())
}

fn normalize_block_flags(mut flags: Bits) -> Bits {
    if flags.contains(Bits::FENCE) && !flags.contains(Bits::WOOD_FENCE) {
        flags.insert(Bits::OTHER_FENCE);
    } else if !flags.contains(Bits::FENCE) {
        flags.remove(Bits::WOOD_FENCE);
    }
    flags
}

#[derive(Default)]
struct ShapeMasks {
    faces: Vec<Option<Bits>>,
    lids: Vec<Option<Bits>>,
    area: Vec<Rect>,
}

impl ShapeMasks {
    fn faces(&mut self, definitions: &BlockDefinitions, shape: ShapeId) -> Bits {
        let index = shape.0 as usize;
        if let Some(Some(mask)) = self.faces.get(index) {
            return *mask;
        }
        let aabbs = definitions.shape(shape);
        let mask = Direction::HORIZONTAL
            .into_iter()
            .enumerate()
            .filter(|(_, dir)| face_test::passes(aabbs, *dir, FaceTest::Full))
            .fold(0u32, |mask, (i, _)| mask | (1u32 << i));
        let mask = Bits::from_bits_retain(mask);
        remember(&mut self.faces, index, mask);
        mask
    }

    fn lid(&mut self, definitions: &BlockDefinitions, shape: ShapeId) -> Bits {
        let index = shape.0 as usize;
        if let Some(Some(mask)) = self.lids.get(index) {
            return *mask;
        }
        let mask = Bits::from_bits_retain(
            face_test::covered_mask(
                definitions.shape(shape),
                Direction::Down,
                &LID_REGIONS,
                &mut self.area,
            ) << LID_SHIFT,
        );
        remember(&mut self.lids, index, mask);
        mask
    }
}

fn remember(slots: &mut Vec<Option<Bits>>, index: usize, mask: Bits) {
    if slots.len() <= index {
        slots.resize(index + 1, None);
    }
    if let Some(slot) = slots.get_mut(index) {
        *slot = Some(mask);
    }
}

fn bake_neighbour(
    definitions: &BlockDefinitions,
    entry: &BlockEntry,
    state: BlockStateId,
    flags: Bits,
    shapes: &mut ShapeMasks,
) -> Bits {
    let mut bits = flags
        & (Bits::POST_OVR
            | Bits::WOOD_FENCE
            | Bits::OTHER_FENCE
            | Bits::PANE
            | Bits::BARS
            | Bits::WALL);
    if !flags.intersects(Bits::EXCEPT | Bits::FENCE | Bits::GATE) {
        bits |= shapes.faces(definitions, definitions.support_shape(state));
    }
    let data = definitions.state(state);
    let lid = if flags.contains(Bits::SIDE_OVR) {
        data.selection_shape
    } else {
        data.collision_shape
    };
    bits |= shapes.lid(definitions, lid);
    if flags.contains(Bits::WALL) && bool_prop(entry, state, "up").unwrap_or(false) {
        bits |= Bits::WALL_UP;
    }
    if flags.contains(Bits::GATE)
        && let Some(PropertyValue::Str(name)) = entry.value_of(state, "facing")
        && let Some(direction) = Direction::from_name(name)
    {
        match direction.axis() {
            Axis::X => bits |= Bits::GATE_X,
            Axis::Z => bits |= Bits::GATE_Z,
            Axis::Y => {}
        }
    }
    bits
}

fn bake_subject(
    entry: &BlockEntry,
    state: BlockStateId,
    flags: Bits,
    neighbour: Bits,
    states: &mut Vec<BlockStateId>,
    offsets: &mut [Option<u32>],
) -> Option<Baked> {
    if flags.contains(Bits::WOOD_FENCE) {
        bake_side(entry, state, SubjectKind::WoodenFence, states, offsets)
    } else if flags.contains(Bits::OTHER_FENCE) {
        bake_side(entry, state, SubjectKind::OtherFence, states, offsets)
    } else if flags.intersects(Bits::PANE | Bits::BARS) {
        bake_side(entry, state, SubjectKind::PaneOrBars, states, offsets)
    } else if flags.contains(Bits::WALL) {
        bake_wall(entry, state, states, offsets)
    } else if neighbour.intersects(Bits::GATE_X | Bits::GATE_Z) {
        let in_wall = bool_prop(entry, state, "in_wall")?;
        let base = entry.with(state, "in_wall", &PropertyValue::Bool(false))?;
        let offset = intern_table(base, states, offsets, |out| {
            out.push(base);
            out.push(entry.with(base, "in_wall", &PropertyValue::Bool(true))?);
            Some(())
        })?;
        let kind = if neighbour.contains(Bits::GATE_X) {
            SubjectKind::GateX
        } else {
            SubjectKind::GateZ
        };
        Some(Baked {
            kit: Kit {
                kind,
                sides: [PropertySet::EMPTY; 4],
                extra: property_bit(entry, "in_wall"),
            },
            value: u8::from(in_wall),
            offset,
        })
    } else {
        None
    }
}

fn property_bit(entry: &BlockEntry, name: &str) -> PropertySet {
    entry
        .properties
        .index_of(name)
        .and_then(|index| PropertySet::EMPTY.with(index))
        .unwrap_or_default()
}

fn side_bits(entry: &BlockEntry) -> [PropertySet; 4] {
    Direction::HORIZONTAL.map(|dir| property_bit(entry, dir.name()))
}

fn intern_kit(kits: &mut Vec<Kit>, subject: Baked) -> Option<Interned> {
    let kit = if let Some(index) = kits.iter().position(|known| *known == subject.kit) {
        index
    } else {
        kits.push(subject.kit);
        kits.len() - 1
    };
    Some(Interned {
        kit: u16::try_from(kit).ok()?,
        value: subject.value,
        offset: subject.offset,
    })
}

fn table_len(kind: SubjectKind) -> usize {
    match kind {
        SubjectKind::WoodenFence | SubjectKind::OtherFence | SubjectKind::PaneOrBars => 16,
        SubjectKind::Wall => usize::from(WALL_STATES),
        SubjectKind::GateX | SubjectKind::GateZ => 2,
    }
}

fn delta_table(
    states: &[BlockStateId],
    offset: u32,
    kind: SubjectKind,
    known: &mut BTreeMap<Vec<i32>, u16>,
    tables: &mut Vec<Box<[i32]>>,
) -> Option<u16> {
    let start = usize::try_from(offset).ok()?;
    let window = states.get(start..start.checked_add(table_len(kind))?)?;
    let base = i32::from(window.first()?.number());
    let deltas: Vec<i32> = window
        .iter()
        .map(|state| i32::from(state.number()) - base)
        .collect();
    if let Some(&table) = known.get(&deltas) {
        return Some(table);
    }
    let table = u16::try_from(tables.len()).ok()?;
    tables.push(deltas.clone().into_boxed_slice());
    known.insert(deltas, table);
    Some(table)
}

fn keep_listed(subject: Subject, code: u8, listed: PropertySet) -> u8 {
    match subject.kit.kind {
        SubjectKind::WoodenFence | SubjectKind::OtherFence | SubjectKind::PaneOrBars => {
            let own = listed_sides(subject, listed);
            (code & !own) | (subject.value & own)
        }
        SubjectKind::Wall => {
            let own = listed_sides(subject, listed);
            let mut code = (0..4)
                .filter(|i| own & (1 << i) != 0)
                .fold(code, |code, i| {
                    set_wall_side(code, i, wall_side(subject.value, i))
                });
            if listed.intersects(subject.kit.extra) {
                code = set_wall_up(code, subject.value >= WALL_SIDES_TOTAL);
            }
            code
        }
        SubjectKind::GateX | SubjectKind::GateZ => {
            if listed.intersects(subject.kit.extra) {
                subject.value
            } else {
                code
            }
        }
    }
}

fn listed_sides(subject: Subject, listed: PropertySet) -> u8 {
    subject
        .kit
        .sides
        .iter()
        .enumerate()
        .filter(|(_, bit)| listed.intersects(**bit))
        .fold(0u8, |mask, (i, _)| mask | (1 << i))
}

fn connects(kind: SubjectKind, n: Bits, side: Direction) -> bool {
    let face = n.face_full(side);
    match kind {
        SubjectKind::WoodenFence => n.contains(Bits::WOOD_FENCE) || n.gate_across(side) || face,
        SubjectKind::OtherFence => n.contains(Bits::OTHER_FENCE) || n.gate_across(side) || face,
        SubjectKind::PaneOrBars => n.intersects(Bits::PANE | Bits::BARS | Bits::WALL) || face,
        SubjectKind::Wall => {
            n.intersects(Bits::WALL | Bits::PANE | Bits::BARS) || n.gate_across(side) || face
        }
        SubjectKind::GateX | SubjectKind::GateZ => false,
    }
}

fn wall_height(above: Bits, i: usize) -> SideHeight {
    if above.lid_arm(i) {
        SideHeight::Tall
    } else {
        SideHeight::Low
    }
}

fn wall_up(code: u8, above: Bits) -> bool {
    if above.contains(Bits::WALL_UP) {
        return true;
    }
    let connected = (0..4).fold(0u8, |m, i| {
        if wall_side(code, i) != SideHeight::None {
            m | (1 << i)
        } else {
            m
        }
    });
    if !matches!(connected, LINE_NS | LINE_EW | LINE_ALL) {
        return true;
    }
    let opp_tall = (wall_side(code, 0) == SideHeight::Tall
        && wall_side(code, 2) == SideHeight::Tall)
        || (wall_side(code, 1) == SideHeight::Tall && wall_side(code, 3) == SideHeight::Tall);
    if opp_tall {
        return false;
    }
    above.intersects(Bits::POST_OVR | Bits::LID_POST)
}

fn wall_side(code: u8, i: usize) -> SideHeight {
    POW3.get(i).map_or(SideHeight::None, |pow| {
        SideHeight::from_digit(usize::from(((code % WALL_SIDES_TOTAL) / pow) % WALL_RADIX))
            .unwrap_or_default()
    })
}

fn set_wall_side(code: u8, i: usize, v: SideHeight) -> u8 {
    POW3.get(i).map_or(code, |pow| {
        code.wrapping_sub(wall_side(code, i).digit().wrapping_mul(*pow))
            .wrapping_add(v.digit().wrapping_mul(*pow))
    })
}

fn set_wall_up(code: u8, up: bool) -> u8 {
    (code % WALL_SIDES_TOTAL).wrapping_add(if up { WALL_SIDES_TOTAL } else { 0 })
}

fn bool_prop(entry: &BlockEntry, state: BlockStateId, name: &str) -> Option<bool> {
    match entry.value_of(state, name)? {
        PropertyValue::Bool(value) => Some(*value),
        _ => None,
    }
}

fn intern_table(
    key: BlockStateId,
    states: &mut Vec<BlockStateId>,
    offsets: &mut [Option<u32>],
    build: impl FnOnce(&mut Vec<BlockStateId>) -> Option<()>,
) -> Option<u32> {
    if let Some(existing) = offsets.get(key.index()).copied().flatten() {
        return Some(existing);
    }
    let start = states.len();
    let offset = u32::try_from(start).ok()?;
    if build(states).is_none() {
        states.truncate(start);
        return None;
    }
    *offsets.get_mut(key.index())? = Some(offset);
    Some(offset)
}

fn bake_side(
    entry: &BlockEntry,
    state: BlockStateId,
    kind: SubjectKind,
    states: &mut Vec<BlockStateId>,
    offsets: &mut [Option<u32>],
) -> Option<Baked> {
    let (mut mask, mut sides_cleared) = (0u8, state);
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        if bool_prop(entry, state, dir.name())? {
            mask |= 1u8 << i;
        }
        sides_cleared = entry.with(sides_cleared, dir.name(), &PropertyValue::Bool(false))?;
    }
    let offset = intern_table(sides_cleared, states, offsets, |out| {
        for bits in 0..16u8 {
            let mut next = sides_cleared;
            for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                let value = PropertyValue::Bool(bits & (1 << i) != 0);
                next = entry.with(next, dir.name(), &value)?;
            }
            out.push(next);
        }
        Some(())
    })?;
    Some(Baked {
        kit: Kit {
            kind,
            sides: side_bits(entry),
            extra: PropertySet::EMPTY,
        },
        value: mask,
        offset,
    })
}

fn bake_wall(
    entry: &BlockEntry,
    state: BlockStateId,
    states: &mut Vec<BlockStateId>,
    offsets: &mut [Option<u32>],
) -> Option<Baked> {
    let (mut code, mut sides_cleared) = (0u8, state);
    for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
        let side = entry.side_height(state, dir.name())?;
        code = set_wall_side(code, i, side);
        sides_cleared = entry.with_side_height(sides_cleared, dir.name(), SideHeight::None)?;
    }
    code = set_wall_up(code, bool_prop(entry, state, "up")?);
    sides_cleared = entry.with(sides_cleared, "up", &PropertyValue::Bool(false))?;
    let offset = intern_table(sides_cleared, states, offsets, |out| {
        for bits in 0..WALL_STATES {
            let mut next = sides_cleared;
            for (i, dir) in Direction::HORIZONTAL.into_iter().enumerate() {
                next = entry.with_side_height(next, dir.name(), wall_side(bits, i))?;
            }
            let up = PropertyValue::Bool(bits >= WALL_SIDES_TOTAL);
            out.push(entry.with(next, "up", &up)?);
        }
        Some(())
    })?;
    Some(Baked {
        kit: Kit {
            kind: SubjectKind::Wall,
            sides: side_bits(entry),
            extra: property_bit(entry, "up"),
        },
        value: code,
        offset,
    })
}
