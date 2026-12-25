use core::convert::Infallible;
use core::fmt;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry, BlockStateFlags, FluidState};
use mcrs_minecraft_block::placement_filter::{
    FaceShape, FaceTest, Offset, PlacementCondition, PlacementRule, StateMatch, SupportPredicate,
    ValueMatch,
};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, StepBlocks, StepSchedule};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::direction::DirectionSet;
use mcrs_minecraft_registries::{Registries, TagEntry, Tags};
use mcrs_minecraft_resource::{ResourceLocationBuf, TagKey};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_voxel::{BlockPos, BlockStateId, StateTable};

use crate::{code_rules, face_test};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockSupport {
    subjects: StateTable<Option<Subject>>,
    programs: Vec<Program>,
    sets: Box<[StateMask]>,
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
        _neighbour_state: BlockStateId,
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
            state
        } else {
            self.air
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct Program {
    node: Node,
    tested: DirectionSet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    True,
    Leaf { at: Offset, set: usize },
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
    #[must_use]
    pub fn inert(definitions: &BlockDefinitions) -> Self {
        Self {
            subjects: StateTable::default(),
            programs: Vec::new(),
            sets: Box::default(),
            air: definitions.default_state_of(Block::Air.id()),
            void_air: definitions.default_state_of(Block::VoidAir.id()),
        }
    }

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
        let mut programs: Vec<(Option<&PlacementRule>, Option<DirectionSet>, Program)> = Vec::new();
        let mut code_programs: Vec<(Id<Block>, usize)> = Vec::new();
        let mut subjects = vec![None; definitions.state_count()];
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
                    let program = definitions.block_index(state).and_then(|block| {
                        code_program(&mut baker, &mut programs, &mut code_programs, block)
                    });
                    if let (Some(program), Some(slot)) = (
                        program.and_then(|program| u16::try_from(program).ok()),
                        subjects.get_mut(state.index()),
                    ) {
                        *slot = Some(Subject {
                            program,
                            part: part_of(entry, state),
                            block: part_block(entry, state, definitions),
                        });
                    }
                    continue;
                };
                let known = programs.iter().position(|(rule, tested, _)| {
                    *rule == Some(&filter.rule) && *tested == filter.tested_directions
                });
                let program = if let Some(index) = known {
                    index
                } else {
                    let node = baker.rule(&filter.rule);
                    let tested = filter
                        .tested_directions
                        .unwrap_or_else(|| directions_of(&node));
                    programs.push((
                        Some(&filter.rule),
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
                        block: part_block(entry, state, definitions),
                    });
                }
            }
        }
        let subjects = StateTable::from_rows(subjects, |subject| {
            subject.map(|subject| {
                (
                    subject.program,
                    subject.part as u8,
                    subject.block.map(Id::number),
                )
            })
        })
        .unwrap_or_default();
        let support = BlockSupport {
            subjects,
            programs: programs
                .into_iter()
                .map(|(_, _, program)| program)
                .collect(),
            sets: baker.sets.into_iter().map(StateMask::from).collect(),
            air: definitions.default_state_of(Block::Air.id()),
            void_air: definitions.default_state_of(Block::VoidAir.id()),
        };
        (support, baker.issues)
    }

    pub fn can_stay<E>(
        &self,
        state: BlockStateId,
        at: BlockPos,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, E>,
    ) -> Result<bool, E> {
        let Some(subject) = self.subject(state) else {
            return Ok(true);
        };
        match subject.part {
            Part::Upper => {
                let below = read(at + Direction::Down.normal())?;
                Ok(self.holds(subject, below, Part::Lower))
            }
            Part::Whole | Part::Lower => self.eval(subject, at, Reads::Every, &mut read),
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
                !tested || self.eval_infallible(subject, at, &mut read)
            }
            (Part::Lower, Direction::Down) => self.eval_infallible(subject, at, &mut read),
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
        self.subjects.get(state).copied().flatten()
    }

    fn holds(&self, subject: Subject, other: BlockStateId, part: Part) -> bool {
        self.subject(other)
            .is_some_and(|other| other.part == part && other.block == subject.block)
    }

    fn eval_infallible(
        &self,
        subject: Subject,
        at: BlockPos,
        read: &mut impl FnMut(BlockPos) -> BlockStateId,
    ) -> bool {
        let Ok(stays) =
            self.eval::<Infallible>(subject, at, Reads::UntilDecided, &mut |pos| Ok(read(pos)));
        stays
    }

    fn eval<E>(
        &self,
        subject: Subject,
        at: BlockPos,
        reads: Reads,
        read: &mut impl FnMut(BlockPos) -> Result<BlockStateId, E>,
    ) -> Result<bool, E> {
        let Some(program) = self.programs.get(usize::from(subject.program)) else {
            return Ok(false);
        };
        let mut walk = Walk {
            read,
            reads,
            failed: None,
        };
        let stays = self.node(&program.node, at, &mut walk);
        match walk.failed {
            Some(error) => Err(error),
            None => Ok(stays),
        }
    }

    fn node<E, R: FnMut(BlockPos) -> Result<BlockStateId, E>>(
        &self,
        node: &Node,
        at: BlockPos,
        walk: &mut Walk<'_, R, E>,
    ) -> bool {
        match node {
            Node::True => true,
            Node::Leaf { at: offset, set } => {
                let pos = at + offset.vector();
                let state = match (walk.read)(pos) {
                    Ok(state) => state,
                    Err(error) => {
                        walk.failed.get_or_insert(error);
                        return false;
                    }
                };
                self.sets
                    .get(*set)
                    .is_some_and(|set| set.contains(state.index()))
            }
            Node::Not(node) => !self.node(node, at, walk),
            Node::AnyOf(nodes) => {
                let mut any = false;
                for node in nodes {
                    any |= self.node(node, at, walk);
                    if any && walk.reads == Reads::UntilDecided {
                        break;
                    }
                }
                any
            }
            Node::AllOf(nodes) => {
                let mut all = true;
                for node in nodes {
                    all &= self.node(node, at, walk);
                    if !all && walk.reads == Reads::UntilDecided {
                        break;
                    }
                }
                all
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    Every,
    UntilDecided,
}

struct Walk<'a, R, E> {
    read: &'a mut R,
    reads: Reads,
    failed: Option<E>,
}

fn code_program(
    baker: &mut Baker<'_>,
    programs: &mut Vec<(Option<&PlacementRule>, Option<DirectionSet>, Program)>,
    code_programs: &mut Vec<(Id<Block>, usize)>,
    block: Id<Block>,
) -> Option<usize> {
    if let Some((_, program)) = code_programs.iter().find(|(owner, _)| *owner == block) {
        return Some(*program);
    }
    let leaves = code_rules::rule_of(baker.definitions, block)?;
    let nodes = leaves
        .into_iter()
        .map(|(at, set)| Node::Leaf {
            at,
            set: baker.intern(set),
        })
        .collect();
    let node = Node::AnyOf(nodes);
    programs.push((
        None,
        None,
        Program {
            node,
            tested: DirectionSet::all(),
        },
    ));
    code_programs.push((block, programs.len() - 1));
    Some(programs.len() - 1)
}

fn part_block(
    entry: &BlockEntry,
    state: BlockStateId,
    definitions: &BlockDefinitions,
) -> Option<Id<Block>> {
    match part_of(entry, state) {
        Part::Whole => None,
        Part::Lower | Part::Upper => definitions.block_index(state),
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
            Node::Leaf { at, .. } => match (at.0, at.direction()) {
                ([0, 0, 0], _) => {}
                (_, Some(direction)) => set.insert(direction),
                (_, None) => return DirectionSet::all(),
            },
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
                    at: Offset(face.opposite().normal().to_array()),
                    set,
                });
            }
        }
        Node::AnyOf(leaves.into_boxed_slice())
    }

    fn predicate(&mut self, predicate: &SupportPredicate) -> Node {
        let leaf = |at: &Offset, set| Node::Leaf { at: *at, set };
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
            SupportPredicate::MatchingFluids {
                offset,
                fluids,
                state,
            } => leaf(offset, self.fluids(fluids, state)),
            SupportPredicate::HasSturdyFace {
                offset,
                direction,
                face_test,
                shape,
            } => {
                let definitions = self.definitions;
                let set = self.states(|state| {
                    let shape = match shape {
                        FaceShape::Support if matches!(face_test, FaceTest::Full) => {
                            return definitions.full_faces(state).contains(*direction);
                        }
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

    fn fluids(&mut self, entries: &[TagEntry], matcher: &StateMatch) -> usize {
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
        self.states(|state| match definitions.state(state).fluid {
            Some(fluid) => members.contains(&fluid.fluid) && matches_fluid(&fluid, matcher),
            None => members.contains(&Fluid::Empty.id()) && matcher.0.is_empty(),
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
        let set = code_rules::state_set(self.definitions, matches);
        self.intern(set)
    }

    fn intern(&mut self, set: FixedBitSet) -> usize {
        if let Some(index) = self.sets.iter().position(|known| *known == set) {
            return index;
        }
        self.sets.push(set);
        self.sets.len() - 1
    }
}

fn matches_fluid(fluid: &FluidState, matcher: &StateMatch) -> bool {
    matcher.0.iter().all(|(property, wanted)| {
        let value = match property.as_str() {
            FluidState::LEVEL => i32::from(fluid.level),
            FluidState::SOURCE => i32::from(fluid.source),
            _ => return false,
        };
        let number = |text: &str| match text {
            "true" => Some(1),
            "false" => Some(0),
            text => text.parse::<i32>().ok(),
        };
        match wanted {
            ValueMatch::Exact(text) => number(text) == Some(value),
            ValueMatch::Range { min, max } => {
                let within = |bound: &Option<String>, inside: fn(i32, i32) -> bool| {
                    bound
                        .as_deref()
                        .is_none_or(|bound| number(bound).is_some_and(|bound| inside(value, bound)))
                };
                within(min, |value, bound| value >= bound)
                    && within(max, |value, bound| value <= bound)
            }
        }
    })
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
