use core::fmt;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry, BlockStateFlags};
use mcrs_minecraft_block::placement_filter::{
    FaceShape, FaceTest, PlacementCondition, PlacementRule, StateMatch, SupportPredicate,
    ValueMatch,
};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, StepBlocks, StepSchedule};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::direction::DirectionSet;
use mcrs_minecraft_registries::{Registries, TagEntry, Tags};
use mcrs_minecraft_resource::{ResourceLocationBuf, TagKey, rl};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::face_test;

#[derive(Clone, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct BlockSupport {
    subjects: Box<[Option<Subject>]>,
    programs: Vec<Program>,
    sets: Vec<FixedBitSet>,
    fences: FenceTable,
    air: BlockStateId,
    void_air: BlockStateId,
}

impl<K: Kinds> BlockBehaviour<K> for BlockSupport {
    fn update_shape<W: StepBlocks + StepSchedule<K>>(
        &self,
        world: &mut W,
        at: BlockPos,
        state: BlockStateId,
        from: Direction,
        _neighbour: BlockPos,
        neighbour_state: BlockStateId,
    ) -> BlockStateId {
        let mut unavailable = None;
        let read = |pos| match world.state(pos) {
            Ok(state) => state,
            Err(why) => {
                unavailable = Some(why);
                self.void_air
            }
        };
        if self.stays_after_update(state, at, from, read) || unavailable.is_some() {
            self.fences.update_side(state, from, neighbour_state)
        } else {
            self.air
        }
    }
}

const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];
const HORIZONTAL_PROPS: [&str; 4] = ["north", "east", "south", "west"];

const fn horizontal_index(direction: Direction) -> Option<usize> {
    match direction {
        Direction::North => Some(0),
        Direction::East => Some(1),
        Direction::South => Some(2),
        Direction::West => Some(3),
        Direction::Down | Direction::Up => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FenceGroup {
    Wooden,
    Other,
}

#[derive(Clone, Copy, Debug)]
struct FenceState {
    group: FenceGroup,
    set_side: [[BlockStateId; 2]; 4],
}

#[derive(Clone, Debug)]
struct FenceTable {
    by_state: Box<[Option<u16>]>,
    entries: Vec<FenceState>,
    wooden: FixedBitSet,
    other: FixedBitSet,
    gate_connects_ns: FixedBitSet,
    gate_connects_ew: FixedBitSet,
    sturdy: [FixedBitSet; 4],
}

impl FenceTable {
    fn bake(definitions: &BlockDefinitions, tags: Option<&Tags<Block>>) -> Self {
        let count = definitions.state_count();
        let mut by_state = vec![None; count].into_boxed_slice();
        let mut entries = Vec::new();
        let mut wooden = FixedBitSet::with_capacity(count);
        let mut other = FixedBitSet::with_capacity(count);
        let mut gate_connects_ns = FixedBitSet::with_capacity(count);
        let mut gate_connects_ew = FixedBitSet::with_capacity(count);
        let mut sturdy = core::array::from_fn(|_| FixedBitSet::with_capacity(count));

        let in_tag = |tag: TagKey<'static, Block>, block: Id<Block>| {
            tags.and_then(|tags| tags.id(tag).map(|id| tags.contains(id, block)))
                .unwrap_or(false)
        };
        let fences_tag: TagKey<'static, Block> = TagKey::new(rl!("minecraft:fences"));
        let wooden_fences_tag: TagKey<'static, Block> = TagKey::new(rl!("minecraft:wooden_fences"));
        let fence_gates_tag: TagKey<'static, Block> = TagKey::new(rl!("minecraft:fence_gates"));
        let leaves_tag: TagKey<'static, Block> = TagKey::new(rl!("minecraft:leaves"));
        let shulkers_tag: TagKey<'static, Block> = TagKey::new(rl!("minecraft:shulker_boxes"));
        let is_exception = |block: Id<Block>| {
            in_tag(leaves_tag, block)
                || in_tag(shulkers_tag, block)
                || matches!(
                    block,
                    b if b == Block::Barrier.id()
                        || b == Block::CarvedPumpkin.id()
                        || b == Block::JackOLantern.id()
                        || b == Block::Melon.id()
                        || b == Block::Pumpkin.id()
                )
        };

        for entry in definitions.blocks() {
            let Some(block_id) = definitions.id_of(entry.identifier.as_str()) else {
                continue;
            };
            let is_fence = in_tag(fences_tag, block_id);
            let is_wooden_fence = is_fence && in_tag(wooden_fences_tag, block_id);
            let is_gate = in_tag(fence_gates_tag, block_id);
            let exception = is_exception(block_id);

            for offset in 0..entry.state_count {
                let Some(state) = entry.state_at(offset) else {
                    continue;
                };
                let idx = state.index();
                if is_fence {
                    if is_wooden_fence {
                        wooden.insert(idx);
                    } else {
                        other.insert(idx);
                    }
                    let mut set_side = [[state; 2]; 4];
                    let mut all_sides = true;
                    for (side_idx, prop) in HORIZONTAL_PROPS.iter().enumerate() {
                        let (Some(off), Some(on)) = (
                            entry.with_text(state, prop, "false"),
                            entry.with_text(state, prop, "true"),
                        ) else {
                            all_sides = false;
                            break;
                        };
                        set_side[side_idx] = [off, on];
                    }
                    if all_sides && let Ok(slot_idx) = u16::try_from(entries.len()) {
                        entries.push(FenceState {
                            group: if is_wooden_fence {
                                FenceGroup::Wooden
                            } else {
                                FenceGroup::Other
                            },
                            set_side,
                        });
                        if let Some(slot) = by_state.get_mut(idx) {
                            *slot = Some(slot_idx);
                        }
                    }
                }
                if is_gate && let Some(facing) = entry.value_of(state, "facing") {
                    if facing.renders_to("east") || facing.renders_to("west") {
                        gate_connects_ns.insert(idx);
                    } else if facing.renders_to("north") || facing.renders_to("south") {
                        gate_connects_ew.insert(idx);
                    }
                }
                if !exception {
                    let shape = definitions.shape(definitions.support_shape(state));
                    for (dir_idx, direction) in HORIZONTAL.iter().enumerate() {
                        if face_test::passes(shape, direction.opposite(), FaceTest::Full) {
                            sturdy[dir_idx].insert(idx);
                        }
                    }
                }
            }
        }

        Self {
            by_state,
            entries,
            wooden,
            other,
            gate_connects_ns,
            gate_connects_ew,
            sturdy,
        }
    }

    fn connects_to(&self, group: FenceGroup, dir_idx: usize, neighbour: BlockStateId) -> bool {
        let idx = neighbour.index();
        let same_fence = match group {
            FenceGroup::Wooden => self.wooden.contains(idx),
            FenceGroup::Other => self.other.contains(idx),
        };
        let matching_gate = match dir_idx {
            0 | 2 => self.gate_connects_ns.contains(idx),
            _ => self.gate_connects_ew.contains(idx),
        };
        same_fence || matching_gate || self.sturdy[dir_idx].contains(idx)
    }

    fn update_side(
        &self,
        state: BlockStateId,
        direction: Direction,
        neighbour: BlockStateId,
    ) -> BlockStateId {
        let Some(dir_idx) = horizontal_index(direction) else {
            return state;
        };
        let Some(entry) = self
            .by_state
            .get(state.index())
            .copied()
            .flatten()
            .and_then(|idx| self.entries.get(usize::from(idx)))
        else {
            return state;
        };
        let connected = self.connects_to(entry.group, dir_idx, neighbour);
        entry.set_side[dir_idx][usize::from(connected)]
    }

    fn connect_all(
        &self,
        mut state: BlockStateId,
        at: BlockPos,
        mut read: impl FnMut(BlockPos) -> BlockStateId,
    ) -> BlockStateId {
        if self
            .by_state
            .get(state.index())
            .copied()
            .flatten()
            .is_none()
        {
            return state;
        }
        for direction in HORIZONTAL {
            let neighbour = read(at + direction.normal());
            state = self.update_side(state, direction, neighbour);
        }
        state
    }
}

#[derive(Clone, Copy, Debug)]
struct Subject {
    program: u16,
    part: Part,
    block: Option<Id<Block>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Whole,
    Lower,
    Upper,
}

#[derive(Clone, Debug)]
struct Program {
    node: Node,
    tested: DirectionSet,
}

#[derive(Clone, Debug)]
enum Node {
    True,
    Leaf { at: Option<Direction>, set: usize },
    Not(Box<Node>),
    AnyOf(Box<[Node]>),
    AllOf(Box<[Node]>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportIssue {
    pub block: ResourceLocationBuf,
    pub missing: Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    Block(ResourceLocationBuf),
    BlockTag(ResourceLocationBuf),
    Fluid(ResourceLocationBuf),
    FluidTag(ResourceLocationBuf),
}

impl fmt::Display for SupportIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, name) = match &self.missing {
            Missing::Block(name) => ("block", name),
            Missing::BlockTag(name) => ("block tag", name),
            Missing::Fluid(name) => ("fluid", name),
            Missing::FluidTag(name) => ("fluid tag", name),
        };
        write!(
            f,
            "the support predicate of {} reads the unknown {what} {name}",
            self.block
        )
    }
}

impl BlockSupport {
    pub fn bake(
        definitions: &BlockDefinitions,
        registries: &Registries,
    ) -> (Self, Vec<SupportIssue>) {
        let tags = registries.tags::<Block>();
        let mut baker = Baker {
            definitions,
            registries,
            tags: tags.as_ref(),
            sets: Vec::new(),
            issues: Vec::new(),
            block: None,
        };
        let mut programs: Vec<(&PlacementRule, Option<DirectionSet>, Program)> = Vec::new();
        let mut subjects = vec![None; definitions.state_count()].into_boxed_slice();
        for entry in definitions.blocks() {
            baker.block = Some(entry.identifier.clone());
            for offset in 0..entry.state_count {
                let Some(state) = entry.state_at(offset) else {
                    continue;
                };
                let lower = || {
                    (part_of(entry, state) == Part::Upper)
                        .then(|| entry.with_text(state, "half", "lower"))
                        .flatten()
                };
                let filter = definitions
                    .placement_filter(state)
                    .or_else(|| lower().and_then(|lower| definitions.placement_filter(lower)));
                let Some(filter) = filter else {
                    continue;
                };
                let known = programs.iter().position(|(rule, tested, _)| {
                    *rule == &filter.rule && *tested == filter.tested_directions
                });
                let program = if let Some(index) = known {
                    index
                } else {
                    let node = baker.rule(&filter.rule);
                    let tested = filter
                        .tested_directions
                        .unwrap_or_else(|| directions_of(&node));
                    programs.push((
                        &filter.rule,
                        filter.tested_directions,
                        Program { node, tested },
                    ));
                    programs.len() - 1
                };
                if let (Ok(program), Some(slot)) =
                    (u16::try_from(program), subjects.get_mut(state.index()))
                {
                    *slot = Some(Subject {
                        program,
                        part: part_of(entry, state),
                        block: definitions.block_index(state),
                    });
                }
            }
        }
        let fences = FenceTable::bake(definitions, tags.as_ref());
        let support = BlockSupport {
            subjects,
            programs: programs
                .into_iter()
                .map(|(_, _, program)| program)
                .collect(),
            sets: baker.sets,
            fences,
            air: definitions.default_state_of(Block::Air.id()),
            void_air: definitions.default_state_of(Block::VoidAir.id()),
        };
        (support, baker.issues)
    }

    pub fn connect_state(
        &self,
        state: BlockStateId,
        at: BlockPos,
        read: impl FnMut(BlockPos) -> BlockStateId,
    ) -> BlockStateId {
        self.fences.connect_all(state, at, read)
    }

    pub fn can_stay(
        &self,
        state: BlockStateId,
        at: BlockPos,
        mut read: impl FnMut(BlockPos) -> BlockStateId,
    ) -> bool {
        let Some(subject) = self.subject(state) else {
            return true;
        };
        match subject.part {
            Part::Upper => self.holds(subject, read(at + Direction::Down.normal()), Part::Lower),
            Part::Whole | Part::Lower => self.eval(subject, at, &mut read),
        }
    }

    pub fn stays_after_update(
        &self,
        state: BlockStateId,
        at: BlockPos,
        from: Direction,
        mut read: impl FnMut(BlockPos) -> BlockStateId,
    ) -> bool {
        let Some(subject) = self.subject(state) else {
            return true;
        };
        match (subject.part, from) {
            (Part::Whole, _) => {
                let tested = self
                    .programs
                    .get(usize::from(subject.program))
                    .is_some_and(|program| program.tested.contains(from));
                !tested || self.eval(subject, at, &mut read)
            }
            (Part::Lower, Direction::Down) => self.eval(subject, at, &mut read),
            (Part::Lower, Direction::Up) => {
                self.holds(subject, read(at + Direction::Up.normal()), Part::Upper)
            }
            (Part::Upper, Direction::Down) => {
                self.holds(subject, read(at + Direction::Down.normal()), Part::Lower)
            }
            _ => true,
        }
    }

    pub fn is_two_part(&self, state: BlockStateId) -> bool {
        self.subject(state)
            .is_some_and(|subject| subject.part != Part::Whole)
    }

    fn subject(&self, state: BlockStateId) -> Option<Subject> {
        self.subjects.get(state.index()).copied().flatten()
    }

    fn holds(&self, subject: Subject, other: BlockStateId, part: Part) -> bool {
        self.subject(other)
            .is_some_and(|other| other.part == part && other.block == subject.block)
    }

    fn eval(
        &self,
        subject: Subject,
        at: BlockPos,
        read: &mut impl FnMut(BlockPos) -> BlockStateId,
    ) -> bool {
        self.programs
            .get(usize::from(subject.program))
            .is_some_and(|program| self.node(&program.node, at, read))
    }

    fn node(
        &self,
        node: &Node,
        at: BlockPos,
        read: &mut impl FnMut(BlockPos) -> BlockStateId,
    ) -> bool {
        match node {
            Node::True => true,
            Node::Leaf { at: offset, set } => {
                let pos = offset.map_or(at, |direction| at + direction.normal());
                let state = read(pos);
                self.sets
                    .get(*set)
                    .is_some_and(|set| set.contains(state.index()))
            }
            Node::Not(node) => !self.node(node, at, read),
            Node::AnyOf(nodes) => nodes.iter().any(|node| self.node(node, at, read)),
            Node::AllOf(nodes) => nodes.iter().all(|node| self.node(node, at, read)),
        }
    }
}

fn part_of(entry: &BlockEntry, state: BlockStateId) -> Part {
    match entry.value_of(state, "half") {
        Some(value) if value.renders_to("lower") => Part::Lower,
        Some(value) if value.renders_to("upper") => Part::Upper,
        _ => Part::Whole,
    }
}

fn directions_of(node: &Node) -> DirectionSet {
    let mut set = DirectionSet::default();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        match node {
            Node::True => {}
            Node::Leaf { at, .. } => {
                if let Some(direction) = at {
                    set.insert(*direction);
                }
            }
            Node::Not(node) => stack.push(node),
            Node::AnyOf(nodes) | Node::AllOf(nodes) => stack.extend(nodes.iter()),
        }
    }
    set
}

struct Baker<'a> {
    definitions: &'a BlockDefinitions,
    registries: &'a Registries,
    tags: Option<&'a Tags<Block>>,
    sets: Vec<FixedBitSet>,
    issues: Vec<SupportIssue>,
    block: Option<ResourceLocationBuf>,
}

impl Baker<'_> {
    fn rule(&mut self, rule: &PlacementRule) -> Node {
        match rule {
            PlacementRule::Predicate(predicate) => self.predicate(predicate),
            PlacementRule::Conditions(conditions) => Node::AnyOf(
                conditions
                    .iter()
                    .map(|condition| self.condition(condition))
                    .collect(),
            ),
        }
    }

    fn condition(&mut self, condition: &PlacementCondition) -> Node {
        let mut leaves = Vec::new();
        for face in &condition.allowed_faces {
            for entry in &condition.block_filter {
                let set = self.blocks(core::slice::from_ref(entry), &StateMatch::default());
                leaves.push(Node::Leaf {
                    at: Some(face.opposite()),
                    set,
                });
            }
        }
        Node::AnyOf(leaves.into_boxed_slice())
    }

    fn predicate(&mut self, predicate: &SupportPredicate) -> Node {
        let leaf =
            |at: &mcrs_minecraft_block::placement_filter::Offset, set| Node::Leaf { at: at.0, set };
        match predicate {
            SupportPredicate::MatchingBlocks {
                offset,
                blocks,
                state,
            } => leaf(offset, self.blocks(blocks, state)),
            SupportPredicate::MatchingBlockTag { offset, tag } => {
                let entry = TagEntry {
                    id: tag.clone(),
                    tag: true,
                    required: true,
                };
                leaf(
                    offset,
                    self.blocks(core::slice::from_ref(&entry), &StateMatch::default()),
                )
            }
            SupportPredicate::MatchingFluids { offset, fluids } => {
                leaf(offset, self.fluids(fluids))
            }
            SupportPredicate::HasSturdyFace {
                offset,
                direction,
                face_test,
                shape,
            } => {
                let definitions = self.definitions;
                let set = self.states(|state| {
                    let shape = match shape {
                        FaceShape::Support => definitions.support_shape(state),
                        FaceShape::Collision => definitions.state(state).collision_shape,
                    };
                    face_test::passes(definitions.shape(shape), *direction, *face_test)
                });
                leaf(offset, set)
            }
            SupportPredicate::Solid { offset } => {
                let set = self.flagged(BlockStateFlags::LEGACY_SOLID);
                leaf(offset, set)
            }
            SupportPredicate::Replaceable { offset } => {
                let set = self.flagged(BlockStateFlags::REPLACEABLE);
                leaf(offset, set)
            }
            SupportPredicate::Not { predicate } => Node::Not(Box::new(self.predicate(predicate))),
            SupportPredicate::AnyOf { predicates } => Node::AnyOf(
                predicates
                    .iter()
                    .map(|predicate| self.predicate(predicate))
                    .collect(),
            ),
            SupportPredicate::AllOf { predicates } => Node::AllOf(
                predicates
                    .iter()
                    .map(|predicate| self.predicate(predicate))
                    .collect(),
            ),
            SupportPredicate::True => Node::True,
        }
    }

    fn flagged(&mut self, flag: BlockStateFlags) -> usize {
        let definitions = self.definitions;
        self.states(|state| definitions.state(state).flags.contains(flag))
    }

    fn blocks(&mut self, entries: &[TagEntry], state: &StateMatch) -> usize {
        let mut members: Vec<Id<Block>> = Vec::new();
        for entry in entries {
            if entry.tag {
                let tag = self
                    .tags
                    .and_then(|tags| tags.id(TagKey::new(entry.id.as_location())));
                match (self.tags, tag) {
                    (Some(tags), Some(tag)) => members.extend(tags.members(tag)),
                    _ => self.miss(Missing::BlockTag(entry.id.clone())),
                }
            } else {
                match self.definitions.id_of(entry.id.as_str()) {
                    Some(block) => members.push(block),
                    None => self.miss(Missing::Block(entry.id.clone())),
                }
            }
        }
        let definitions = self.definitions;
        self.states(|candidate| {
            let Some(block) = definitions.block_index(candidate) else {
                return false;
            };
            members.contains(&block)
                && definitions
                    .entry(block)
                    .is_some_and(|entry| matches_state(entry, candidate, state))
        })
    }

    fn fluids(&mut self, entries: &[TagEntry]) -> usize {
        let mut members: Vec<Id<Fluid>> = Vec::new();
        let registries = self.registries;
        for entry in entries {
            if entry.tag {
                let tags = registries.tags::<Fluid>();
                let tag = tags
                    .as_ref()
                    .and_then(|tags| tags.id(TagKey::new(entry.id.as_location())));
                match (&tags, tag) {
                    (Some(tags), Some(tag)) => members.extend(tags.members(tag)),
                    _ => self.miss(Missing::FluidTag(entry.id.clone())),
                }
                continue;
            }
            let fluid = registries
                .entries::<Fluid>()
                .and_then(|fluids| fluids.by_name(entry.id.as_location()));
            match fluid {
                Some(fluid) => members.push(fluid),
                None => self.miss(Missing::Fluid(entry.id.clone())),
            }
        }
        let definitions = self.definitions;
        self.states(|state| {
            let fluid = definitions
                .state(state)
                .fluid
                .map_or(Fluid::Empty.id(), |fluid| fluid.fluid);
            members.contains(&fluid)
        })
    }

    fn miss(&mut self, missing: Missing) {
        if let Some(block) = &self.block {
            self.issues.push(SupportIssue {
                block: block.clone(),
                missing,
            });
        }
    }

    fn states(&mut self, matches: impl Fn(BlockStateId) -> bool) -> usize {
        let mut set = FixedBitSet::with_capacity(self.definitions.state_count());
        for state in self.definitions.states().filter(|state| matches(*state)) {
            set.insert(state.index());
        }
        if let Some(index) = self.sets.iter().position(|known| *known == set) {
            return index;
        }
        self.sets.push(set);
        self.sets.len() - 1
    }
}

fn matches_state(entry: &BlockEntry, state: BlockStateId, matcher: &StateMatch) -> bool {
    matcher.0.iter().all(|(property, wanted)| {
        let Some(value) = entry.value_of(state, property) else {
            return false;
        };
        match wanted {
            ValueMatch::Exact(text) => value.renders_to(text),
            ValueMatch::Range { min, max } => {
                let Some(values) = entry
                    .properties
                    .0
                    .iter()
                    .find(|declared| &*declared.name == property)
                    .map(|declared| &declared.values)
                else {
                    return false;
                };
                let rank = |text: &str| values.iter().position(|value| value.renders_to(text));
                let Some(at) = values.iter().position(|candidate| candidate == value) else {
                    return false;
                };
                let within = |bound: &Option<String>, inside: fn(usize, usize) -> bool| {
                    bound
                        .as_deref()
                        .is_none_or(|bound| rank(bound).is_some_and(|bound| inside(at, bound)))
                };
                within(min, |at, bound| at >= bound) && within(max, |at, bound| at <= bound)
            }
        }
    })
}
