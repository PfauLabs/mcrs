use std::fmt;
use std::num::NonZeroUsize;
use std::ops::Range;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClimateParameters {
    pub temperature: ParameterRange,
    pub humidity: ParameterRange,
    pub continentalness: ParameterRange,
    pub erosion: ParameterRange,
    pub depth: ParameterRange,
    pub weirdness: ParameterRange,
    pub offset: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParameterRange {
    Point(f64),
    Range([f64; 2]),
}

pub fn quantize_coord(coord: f32) -> i64 {
    (coord * 10000.0) as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
    pub min: i64,
    pub max: i64,
}

impl Parameter {
    pub fn point(value: f32) -> Self {
        Self::span(value, value)
    }

    pub fn span(min: f32, max: f32) -> Self {
        assert!(min <= max, "climate span min > max: {min} > {max}");
        Parameter {
            min: quantize_coord(min),
            max: quantize_coord(max),
        }
    }

    pub fn union(self, other: Parameter) -> Self {
        Parameter {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn overlaps(self, other: Parameter) -> bool {
        self == other || self.min.max(other.min) < self.max.min(other.max)
    }

    #[inline]
    pub fn distance(self, target: i64) -> i64 {
        target
            .saturating_sub(self.max)
            .saturating_add(1)
            .max(self.min.saturating_sub(target))
            .max(0)
    }
}

fn saturating_add_square(total: i64, distance: i64) -> i64 {
    total.saturating_add(distance.saturating_mul(distance))
}

impl From<&ParameterRange> for Parameter {
    fn from(range: &ParameterRange) -> Self {
        match *range {
            ParameterRange::Point(value) => Parameter::point(value as f32),
            ParameterRange::Range([min, max]) => Parameter::span(min as f32, max as f32),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterPoint {
    pub temperature: Parameter,
    pub humidity: Parameter,
    pub continentalness: Parameter,
    pub erosion: Parameter,
    pub depth: Parameter,
    pub weirdness: Parameter,
    pub offset: i64,
}

impl ParameterPoint {
    pub fn fitness(&self, target: TargetPoint) -> i64 {
        let terms = [
            self.temperature.distance(target.temperature),
            self.humidity.distance(target.humidity),
            self.continentalness.distance(target.continentalness),
            self.erosion.distance(target.erosion),
            self.depth.distance(target.depth),
            self.weirdness.distance(target.weirdness),
            self.offset,
        ];
        terms.iter().map(|term| term * term).sum()
    }
}

impl ParameterPoint {
    pub fn indistinguishable_from(&self, other: &ParameterPoint) -> bool {
        self.offset == other.offset
            && self.temperature.overlaps(other.temperature)
            && self.humidity.overlaps(other.humidity)
            && self.continentalness.overlaps(other.continentalness)
            && self.erosion.overlaps(other.erosion)
            && self.depth.overlaps(other.depth)
            && self.weirdness.overlaps(other.weirdness)
    }
}

impl From<&ClimateParameters> for ParameterPoint {
    fn from(parameters: &ClimateParameters) -> Self {
        ParameterPoint {
            temperature: (&parameters.temperature).into(),
            humidity: (&parameters.humidity).into(),
            continentalness: (&parameters.continentalness).into(),
            erosion: (&parameters.erosion).into(),
            depth: (&parameters.depth).into(),
            weirdness: (&parameters.weirdness).into(),
            offset: quantize_coord(parameters.offset as f32),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetPoint {
    pub temperature: i64,
    pub humidity: i64,
    pub continentalness: i64,
    pub erosion: i64,
    pub depth: i64,
    pub weirdness: i64,
}

impl TargetPoint {
    pub fn new(
        temperature: f32,
        humidity: f32,
        continentalness: f32,
        erosion: f32,
        depth: f32,
        weirdness: f32,
    ) -> Self {
        TargetPoint {
            temperature: quantize_coord(temperature),
            humidity: quantize_coord(humidity),
            continentalness: quantize_coord(continentalness),
            erosion: quantize_coord(erosion),
            depth: quantize_coord(depth),
            weirdness: quantize_coord(weirdness),
        }
    }
}

type Coords = [i64; 7];

impl ParameterPoint {
    fn space(&self) -> [Parameter; 7] {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.depth,
            self.weirdness,
            Parameter {
                min: self.offset,
                max: self.offset,
            },
        ]
    }
}

impl TargetPoint {
    fn coords(self) -> Coords {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.depth,
            self.weirdness,
            0,
        ]
    }
}

#[inline]
fn bound_distance(space: &[Parameter; 7], target: &Coords) -> i64 {
    space
        .iter()
        .zip(target)
        .fold(0, |total, (parameter, &target)| {
            saturating_add_square(total, parameter.distance(target))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyParameterList;

impl fmt::Display for EmptyParameterList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a multi-noise parameter list holds no entry")
    }
}

impl std::error::Error for EmptyParameterList {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClimateMatch<V> {
    Unique(V),
    Ambiguous,
}

#[derive(Debug, Clone, Copy)]
struct Leaf {
    space: [Parameter; 7],
    value: u32,
}

#[derive(Debug, Clone)]
enum Node {
    Leaf(Leaf),
    SubTree {
        space: [Parameter; 7],
        children: Vec<Node>,
    },
}

impl Node {
    fn space(&self) -> &[Parameter; 7] {
        match self {
            Node::Leaf(leaf) => &leaf.space,
            Node::SubTree { space, .. } => space,
        }
    }
}

#[derive(Debug, Clone)]
struct Run<N> {
    head: N,
    tail: Vec<N>,
}

impl<N> Run<N> {
    fn len(&self) -> usize {
        self.tail.len() + 1
    }

    fn iter(&self) -> impl Iterator<Item = &N> {
        std::iter::once(&self.head).chain(&self.tail)
    }

    fn into_iter(self) -> impl Iterator<Item = N> {
        std::iter::once(self.head).chain(self.tail)
    }

    fn map<M>(self, mut f: impl FnMut(N) -> M) -> Run<M> {
        Run {
            head: f(self.head),
            tail: self.tail.into_iter().map(f).collect(),
        }
    }

    fn sorted_by<K: Ord>(self, key: impl Fn(&N) -> K) -> Self {
        let mut head = (key(&self.head), 0usize, self.head);
        let mut tail: Vec<(K, usize, N)> = self
            .tail
            .into_iter()
            .enumerate()
            .map(|(at, node)| (key(&node), at + 1, node))
            .collect();
        for entry in &mut tail {
            if (&entry.0, entry.1) < (&head.0, head.1) {
                std::mem::swap(&mut head, entry);
            }
        }
        tail.sort_unstable_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        Run {
            head: head.2,
            tail: tail.into_iter().map(|(_, _, node)| node).collect(),
        }
    }

    fn chunked(self, per_run: NonZeroUsize) -> Run<Run<N>> {
        let width = per_run.get() - 1;
        let mut rest = self.tail.into_iter();
        let head = Run {
            head: self.head,
            tail: rest.by_ref().take(width).collect(),
        };
        let mut tail = Vec::new();
        while let Some(next) = rest.next() {
            tail.push(Run {
                head: next,
                tail: rest.by_ref().take(width).collect(),
            });
        }
        Run { head, tail }
    }
}

#[derive(Debug, Clone, Default)]
struct Tree {
    min: [Vec<i64>; 6],
    max: [Vec<i64>; 6],
    offset: Vec<i64>,
    value: Vec<u32>,
    children_start: Vec<u32>,
    children_count: Vec<u32>,
    reach: i64,
    farthest_offset: i64,
}

fn push_node(tree: &mut Tree, space: &[Parameter; 7], value: u32, children: Range<usize>) {
    let [.., offset] = space;
    for ((min, max), parameter) in tree.min.iter_mut().zip(&mut tree.max).zip(space) {
        min.push(parameter.min);
        max.push(parameter.max);
    }
    for parameter in space {
        tree.reach = tree
            .reach
            .max(parameter.min.saturating_abs())
            .max(parameter.max.saturating_abs());
    }
    let squared = saturating_add_square(0, offset.distance(0));
    tree.farthest_offset = tree.farthest_offset.max(squared);
    tree.offset.push(squared);
    tree.value.push(value);
    tree.children_start.push(children.start as u32);
    tree.children_count.push(children.len() as u32);
}

fn flatten(root: Node) -> Tree {
    let mut tree = Tree::default();
    let mut queued = 1;
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(node) = queue.pop_front() {
        match node {
            Node::Leaf(leaf) => push_node(&mut tree, &leaf.space, leaf.value, 0..0),
            Node::SubTree { space, children } => {
                let start = queued;
                queued += children.len();
                push_node(&mut tree, &space, 0, start..queued);
                queue.extend(children);
            }
        }
    }
    tree
}

const EXACT_REACH: i64 = 1 << 28;
const EXACT_OFFSET: i64 = 1 << 62;

fn is_exact_for(tree: &Tree, target: &Coords) -> bool {
    tree.reach <= EXACT_REACH
        && tree.farthest_offset <= EXACT_OFFSET
        && target
            .iter()
            .all(|coord| coord.saturating_abs() <= EXACT_REACH)
}

#[derive(Clone, Copy)]
enum Arithmetic {
    Checked,
    Exact,
}

struct Children<'t> {
    range: Range<usize>,
    distances: [i64; CHILDREN_PER_NODE],
    counts: &'t [u32],
    values: &'t [u32],
}

#[inline]
fn children<'t>(
    tree: &'t Tree,
    at: usize,
    target: &Coords,
    add_gap: impl Fn(i64, Parameter, i64) -> Option<i64>,
) -> Option<Children<'t>> {
    let start = *tree.children_start.get(at)? as usize;
    let range = start..start + *tree.children_count.get(at)? as usize;
    let mut distances = [0i64; CHILDREN_PER_NODE];
    distances
        .get_mut(..range.len())?
        .copy_from_slice(tree.offset.get(range.clone())?);
    for ((min, max), &target) in tree.min.iter().zip(&tree.max).zip(target) {
        let (min, max) = (min.get(range.clone())?, max.get(range.clone())?);
        for ((total, &min), &max) in distances.iter_mut().zip(min).zip(max) {
            *total = add_gap(*total, Parameter { min, max }, target)?;
        }
    }
    Some(Children {
        counts: tree.children_count.get(range.clone())?,
        values: tree.value.get(range.clone())?,
        range,
        distances,
    })
}

#[derive(Clone, Copy)]
struct Candidate {
    slot: u32,
    distance: i64,
}

fn search(
    tree: &Tree,
    at: usize,
    target: &Coords,
    best: Candidate,
    arithmetic: Arithmetic,
) -> Candidate {
    let children = match arithmetic {
        Arithmetic::Checked => children(tree, at, target, |total, parameter, target| {
            Some(saturating_add_square(total, parameter.distance(target)))
        }),
        Arithmetic::Exact => children(tree, at, target, exact_add_gap),
    };
    let Some(children) = children else {
        return best;
    };
    let mut best = best;
    for (((child, &distance), &grandchildren), &value) in children
        .range
        .zip(&children.distances)
        .zip(children.counts)
        .zip(children.values)
    {
        if best.distance <= distance {
            continue;
        }
        let found = if grandchildren == 0 {
            Candidate {
                slot: value,
                distance,
            }
        } else {
            search(tree, child, target, best, arithmetic)
        };
        if found.distance < best.distance {
            best = found;
        }
    }
    best
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nearest {
    Unique { slot: u32, distance: i64 },
    Tied { distance: i64 },
}

impl Nearest {
    fn distance(self) -> i64 {
        match self {
            Nearest::Unique { distance, .. } | Nearest::Tied { distance } => distance,
        }
    }

    fn at_distance(self, distance: i64) -> Self {
        match self {
            Nearest::Unique { slot, .. } => Nearest::Unique { slot, distance },
            Nearest::Tied { .. } => Nearest::Tied { distance },
        }
    }
}

fn checked_add_square(total: i64, distance: i64) -> Option<i64> {
    distance.checked_mul(distance)?.checked_add(total)
}

#[inline]
fn exact_add_gap(total: i64, parameter: Parameter, target: i64) -> Option<i64> {
    let gap = (target - parameter.max + 1)
        .max(parameter.min - target)
        .max(0);
    Some(total + gap * gap)
}

fn search_unique(
    tree: &Tree,
    at: usize,
    target: &Coords,
    best: &mut Option<Nearest>,
    bound: i64,
    arithmetic: Arithmetic,
) -> Option<()> {
    let children = match arithmetic {
        Arithmetic::Checked => children(tree, at, target, |total, parameter, target| {
            checked_add_square(total, parameter.distance(target))
        })?,
        Arithmetic::Exact => children(tree, at, target, exact_add_gap)?,
    };
    for (((child, &distance), &grandchildren), &value) in children
        .range
        .zip(&children.distances)
        .zip(children.counts)
        .zip(children.values)
    {
        if distance > bound {
            continue;
        }
        let pruned = match *best {
            Some(Nearest::Unique {
                distance: nearest, ..
            }) => nearest < distance,
            Some(Nearest::Tied { distance: nearest }) => nearest <= distance,
            None => false,
        };
        if pruned {
            continue;
        }
        let nearest = best.map_or(i64::MAX, Nearest::distance);
        if grandchildren != 0 {
            search_unique(tree, child, target, best, bound, arithmetic)?;
        } else if distance < nearest {
            *best = Some(Nearest::Unique {
                slot: value,
                distance,
            });
        } else if let Some(best) = best {
            *best = Nearest::Tied { distance };
        }
    }
    Some(())
}

const NEUTRAL_DEPTH: Parameter = Parameter { min: 0, max: 1 };

const NEUTRAL_DEPTH_TARGET: i64 = 0;

const MAX_DEPTH_GROUPS: usize = 8;

#[derive(Debug, Clone)]
struct DepthGroup {
    depth: Parameter,
    bounds: [Parameter; 6],
    tree: Tree,
}

#[derive(Debug, Clone)]
enum DepthGroups {
    Grouped(Vec<DepthGroup>),
    Ungrouped,
}

impl DepthGroup {
    fn farthest_distance(&self, target: &Coords) -> Option<i64> {
        let mut total = self.tree.farthest_offset;
        for (bound, &target) in self.bounds.iter().zip(target) {
            let distance = target
                .checked_sub(bound.min)?
                .checked_add(1)?
                .max(bound.max.checked_sub(target)?)
                .max(0);
            total = checked_add_square(total, distance)?;
        }
        Some(total)
    }

    fn bound(&self, seed: Option<&ParameterPoint>, target: &Coords) -> i64 {
        let space = seed.map(|point| {
            ParameterPoint {
                depth: NEUTRAL_DEPTH,
                ..*point
            }
            .space()
        });
        space
            .filter(|_| self.farthest_distance(target).is_some())
            .and_then(|space| checked_leaf_distance(&space, target))
            .unwrap_or(i64::MAX)
    }
}

fn checked_leaf_distance(space: &[Parameter; 7], target: &Coords) -> Option<i64> {
    space
        .iter()
        .zip(target)
        .try_fold(0, |total, (parameter, &target)| {
            checked_add_square(total, parameter.distance(target))
        })
}

fn depth_groups<T>(values: &[(ParameterPoint, T)]) -> DepthGroups {
    let mut groups: Vec<(Parameter, Run<Leaf>)> = Vec::new();
    for (slot, (point, _)) in values.iter().enumerate() {
        let leaf = Leaf {
            space: ParameterPoint {
                depth: NEUTRAL_DEPTH,
                ..*point
            }
            .space(),
            value: slot as u32,
        };
        let full = groups.len() == MAX_DEPTH_GROUPS;
        match groups.iter_mut().find(|(depth, _)| *depth == point.depth) {
            Some((_, leaves)) => leaves.tail.push(leaf),
            None if full => return DepthGroups::Ungrouped,
            None => groups.push((
                point.depth,
                Run {
                    head: leaf,
                    tail: Vec::new(),
                },
            )),
        }
    }
    DepthGroups::Grouped(
        groups
            .into_iter()
            .map(|(depth, leaves)| {
                let root = match build_node(leaves, CHILDREN_PER_NODE).node {
                    Node::Leaf(leaf) => Node::SubTree {
                        space: leaf.space,
                        children: vec![Node::Leaf(leaf)],
                    },
                    subtree @ Node::SubTree { .. } => subtree,
                };
                let [bounds @ .., _] = *root.space();
                DepthGroup {
                    depth,
                    bounds,
                    tree: flatten(root),
                }
            })
            .collect(),
    )
}

fn column_of(target: TargetPoint) -> TargetPoint {
    TargetPoint {
        depth: NEUTRAL_DEPTH_TARGET,
        ..target
    }
}

fn group_nearest<T>(
    list: &ParameterList<T>,
    groups: &[DepthGroup],
    column: TargetPoint,
    seeds: &mut [Option<u32>; MAX_DEPTH_GROUPS],
) -> Option<[Option<Nearest>; MAX_DEPTH_GROUPS]> {
    let coords = column.coords();
    let mut nearest = [None; MAX_DEPTH_GROUPS];
    for ((best, group), seed) in nearest.iter_mut().zip(groups).zip(seeds) {
        let point = seed
            .and_then(|slot| list.values.get(slot as usize))
            .map(|(point, _)| point);
        let arithmetic = if is_exact_for(&group.tree, &coords) {
            Arithmetic::Exact
        } else {
            Arithmetic::Checked
        };
        search_unique(
            &group.tree,
            0,
            &coords,
            best,
            group.bound(point, &coords),
            arithmetic,
        )?;
        if let Some(Nearest::Unique { slot, .. }) = *best {
            *seed = Some(slot);
        }
    }
    Some(nearest)
}

#[derive(Debug, Clone, Copy)]
enum ColumnNearest {
    Unsearched,
    Grouped([Option<Nearest>; MAX_DEPTH_GROUPS]),
    Overflowed,
}

#[derive(Debug, Clone)]
pub struct ClimateCursor<'a, T> {
    list: &'a ParameterList<T>,
    last: Option<usize>,
    column: Option<TargetPoint>,
    nearest: ColumnNearest,
    seeds: [Option<u32>; MAX_DEPTH_GROUPS],
}

impl<'a, T> ClimateCursor<'a, T> {
    pub fn find_value(&mut self, target: TargetPoint) -> Option<&'a T> {
        let slot = self.find_slot(target);
        self.list.value(slot)
    }

    pub fn find_slot(&mut self, target: TargetPoint) -> usize {
        match self.grouped_slot(target) {
            ClimateMatch::Unique(slot) => {
                self.last = Some(slot);
                slot
            }
            ClimateMatch::Ambiguous => self.list.nearest_from(target, &mut self.last),
        }
    }

    pub fn find_planar_value(&mut self, target: TargetPoint) -> Option<&'a T> {
        let slot = self.list.nearest_from(target, &mut self.last);
        self.list.value(slot)
    }

    pub fn find_unique_value(&mut self, target: TargetPoint) -> Option<ClimateMatch<&'a T>> {
        match self.grouped_slot(target) {
            ClimateMatch::Unique(slot) => {
                self.last = Some(slot);
                self.list.value(slot).map(ClimateMatch::Unique)
            }
            ClimateMatch::Ambiguous => Some(ClimateMatch::Ambiguous),
        }
    }

    pub fn find_unique_values_along_depth(
        &mut self,
        column: TargetPoint,
        depths: &[f32],
        out: &mut [T],
    ) -> Option<ClimateMatch<()>>
    where
        T: Copy,
    {
        let list = self.list;
        let DepthGroups::Grouped(groups) = &list.depth_groups else {
            return Some(ClimateMatch::Ambiguous);
        };
        let Some(nearest) = self.column_nearest(groups, column_of(column)) else {
            return Some(ClimateMatch::Ambiguous);
        };
        let mut last = None;
        let mut found = Some(ClimateMatch::Unique(()));
        for (&depth, out) in depths.iter().zip(out) {
            let ClimateMatch::Unique(slot) = depth_slot(groups, nearest, quantize_coord(depth))
            else {
                found = Some(ClimateMatch::Ambiguous);
                break;
            };
            let Some(value) = list.value(slot) else {
                found = None;
                break;
            };
            last = Some(slot);
            *out = *value;
        }
        if last.is_some() {
            self.last = last;
        }
        found
    }

    fn grouped_slot(&mut self, target: TargetPoint) -> ClimateMatch<usize> {
        let list = self.list;
        let DepthGroups::Grouped(groups) = &list.depth_groups else {
            return ClimateMatch::Ambiguous;
        };
        match self.column_nearest(groups, column_of(target)) {
            Some(nearest) => depth_slot(groups, nearest, target.depth),
            None => ClimateMatch::Ambiguous,
        }
    }

    fn column_nearest(
        &mut self,
        groups: &[DepthGroup],
        column: TargetPoint,
    ) -> Option<&[Option<Nearest>; MAX_DEPTH_GROUPS]> {
        if self.column != Some(column) {
            self.column = Some(column);
            self.nearest = group_nearest(self.list, groups, column, &mut self.seeds)
                .map_or(ColumnNearest::Overflowed, ColumnNearest::Grouped);
        }
        match &self.nearest {
            ColumnNearest::Grouped(nearest) => Some(nearest),
            ColumnNearest::Unsearched | ColumnNearest::Overflowed => None,
        }
    }
}

fn depth_slot(
    groups: &[DepthGroup],
    nearest: &[Option<Nearest>; MAX_DEPTH_GROUPS],
    depth: i64,
) -> ClimateMatch<usize> {
    let mut best: Option<Nearest> = None;
    for (group, nearest) in groups.iter().zip(nearest.iter()) {
        let Some(nearest) = nearest else {
            continue;
        };
        let Some(distance) = checked_add_square(nearest.distance(), group.depth.distance(depth))
        else {
            return ClimateMatch::Ambiguous;
        };
        best = match best {
            Some(best) if distance > best.distance() => Some(best),
            Some(best) if distance == best.distance() => Some(Nearest::Tied { distance }),
            _ => Some(nearest.at_distance(distance)),
        };
    }
    match best {
        Some(Nearest::Unique { slot, .. }) => ClimateMatch::Unique(slot as usize),
        Some(Nearest::Tied { .. }) | None => ClimateMatch::Ambiguous,
    }
}

const CHILDREN_PER_NODE: usize = 19;

fn union_with(mut space: [Parameter; 7], other: &[Parameter; 7]) -> [Parameter; 7] {
    for (slot, parameter) in space.iter_mut().zip(other) {
        *slot = slot.union(*parameter);
    }
    space
}

fn union_space(leaves: &Run<Leaf>) -> [Parameter; 7] {
    leaves.tail.iter().fold(leaves.head.space, |space, leaf| {
        union_with(space, &leaf.space)
    })
}

fn total_magnitude(space: &[Parameter; 7]) -> i64 {
    space
        .iter()
        .map(|parameter| ((parameter.min + parameter.max) / 2).abs())
        .sum()
}

#[derive(Clone, Copy)]
enum Bounds {
    Relative,
    Absolute,
}

fn centres(space: &[Parameter; 7], dimension: usize, bounds: Bounds) -> [i64; 7] {
    let mut out = [0i64; 7];
    for (slot, parameter) in out.iter_mut().zip(space.iter().cycle().skip(dimension)) {
        let centre = (parameter.min + parameter.max) / 2;
        *slot = match bounds {
            Bounds::Absolute => centre.abs(),
            Bounds::Relative => centre,
        };
    }
    out
}

fn bucket_size(count: usize, children_per_node: usize) -> NonZeroUsize {
    let size = children_per_node
        .pow(((count as f64 - 0.01).ln() / (children_per_node as f64).ln()).floor() as u32);
    NonZeroUsize::new(size).unwrap_or(NonZeroUsize::MIN)
}

fn space_cost(space: &[Parameter; 7]) -> i64 {
    space
        .iter()
        .map(|parameter| (parameter.max - parameter.min).abs())
        .sum()
}

fn bucketed_cost(leaves: &Run<Leaf>, per_bucket: NonZeroUsize) -> i64 {
    let mut rest = leaves.iter();
    std::iter::from_fn(|| {
        let first = rest.next()?;
        Some(
            rest.by_ref()
                .take(per_bucket.get() - 1)
                .fold(first.space, |space, leaf| union_with(space, &leaf.space)),
        )
    })
    .map(|space| space_cost(&space))
    .sum()
}

struct Built {
    node: Node,
    leftmost: Leaf,
}

fn build_node(leaves: Run<Leaf>, children_per_node: usize) -> Built {
    if leaves.tail.is_empty() {
        return Built {
            node: Node::Leaf(leaves.head),
            leftmost: leaves.head,
        };
    }
    let space = union_space(&leaves);
    if leaves.len() <= children_per_node {
        let children = leaves.sorted_by(|leaf| total_magnitude(&leaf.space));
        return Built {
            leftmost: children.head,
            node: Node::SubTree {
                space,
                children: children.into_iter().map(Node::Leaf).collect(),
            },
        };
    }

    let per_bucket = bucket_size(leaves.len(), children_per_node);
    let mut leaves = leaves;
    let mut best_dimension = 0;
    let mut lowest_cost = i64::MAX;
    for dimension in 0..7 {
        leaves = leaves.sorted_by(|leaf| centres(&leaf.space, dimension, Bounds::Relative));
        let cost = bucketed_cost(&leaves, per_bucket);
        if cost < lowest_cost {
            lowest_cost = cost;
            best_dimension = dimension;
        }
    }

    let subtrees = leaves
        .sorted_by(|leaf| centres(&leaf.space, best_dimension, Bounds::Relative))
        .chunked(per_bucket)
        .map(|bucket| (union_space(&bucket), bucket))
        .sorted_by(|(space, _)| centres(space, best_dimension, Bounds::Absolute))
        .map(|(_, bucket)| build_node(bucket, children_per_node));
    Built {
        leftmost: subtrees.head.leftmost,
        node: Node::SubTree {
            space,
            children: subtrees.into_iter().map(|subtree| subtree.node).collect(),
        },
    }
}

#[derive(Debug, Clone)]
pub struct ParameterList<T> {
    values: Vec<(ParameterPoint, T)>,
    tree: Tree,
    leftmost: Leaf,
    depth_groups: DepthGroups,
}

impl<T> ParameterList<T> {
    pub fn new(first: (ParameterPoint, T), rest: Vec<(ParameterPoint, T)>) -> Self {
        let leaf = |slot: usize, point: &ParameterPoint| Leaf {
            space: point.space(),
            value: slot as u32,
        };
        let leaves = Run {
            head: leaf(0, &first.0),
            tail: rest
                .iter()
                .enumerate()
                .map(|(slot, (point, _))| leaf(slot + 1, point))
                .collect(),
        };
        let built = build_node(leaves, CHILDREN_PER_NODE);
        let values: Vec<(ParameterPoint, T)> = std::iter::once(first).chain(rest).collect();
        let depth_groups = depth_groups(&values);
        ParameterList {
            values,
            tree: flatten(built.node),
            leftmost: built.leftmost,
            depth_groups,
        }
    }

    pub fn try_new(values: Vec<(ParameterPoint, T)>) -> Result<Self, EmptyParameterList> {
        let mut values = values.into_iter();
        let first = values.next().ok_or(EmptyParameterList)?;
        Ok(Self::new(first, values.collect()))
    }

    pub fn map_values<U>(&self, mut f: impl FnMut(&T) -> U) -> ParameterList<U> {
        ParameterList {
            values: self
                .values
                .iter()
                .map(|(point, value)| (*point, f(value)))
                .collect(),
            tree: self.tree.clone(),
            leftmost: self.leftmost,
            depth_groups: self.depth_groups.clone(),
        }
    }

    pub fn try_map_values<U, E>(
        &self,
        mut f: impl FnMut(&T) -> Result<U, E>,
    ) -> Result<ParameterList<U>, E> {
        Ok(ParameterList {
            values: self
                .values
                .iter()
                .map(|(point, value)| Ok((*point, f(value)?)))
                .collect::<Result<_, E>>()?,
            tree: self.tree.clone(),
            leftmost: self.leftmost,
            depth_groups: self.depth_groups.clone(),
        })
    }

    pub fn values(&self) -> impl ExactSizeIterator<Item = &T> {
        self.values.iter().map(|(_, value)| value)
    }

    pub fn value(&self, slot: usize) -> Option<&T> {
        self.values.get(slot).map(|(_, value)| value)
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn cursor(&self) -> ClimateCursor<'_, T> {
        ClimateCursor {
            list: self,
            last: None,
            column: None,
            nearest: ColumnNearest::Unsearched,
            seeds: [None; MAX_DEPTH_GROUPS],
        }
    }

    pub fn find_value(&self, target: TargetPoint) -> Option<&T> {
        self.cursor().find_value(target)
    }

    fn nearest_from(&self, target: TargetPoint, last: &mut Option<usize>) -> usize {
        let coords = target.coords();
        let warm = last.and_then(|slot| {
            let (point, _) = self.values.get(slot)?;
            Some(Candidate {
                slot: slot as u32,
                distance: bound_distance(&point.space(), &coords),
            })
        });
        let seed = warm.unwrap_or(Candidate {
            slot: self.leftmost.value,
            distance: bound_distance(&self.leftmost.space, &coords),
        });
        let arithmetic = if is_exact_for(&self.tree, &coords) {
            Arithmetic::Exact
        } else {
            Arithmetic::Checked
        };
        let slot = search(&self.tree, 0, &coords, seed, arithmetic).slot as usize;
        *last = Some(slot);
        slot
    }

    pub fn find_value_brute_force(&self, target: TargetPoint) -> Option<&T> {
        let (mut best, rest) = self.values.split_first()?;
        let mut best_fitness = best.0.fitness(target);
        for candidate in rest {
            let fitness = candidate.0.fitness(target);
            if fitness < best_fitness {
                best_fitness = fitness;
                best = candidate;
            }
        }
        Some(&best.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list_of<T>(values: Vec<(ParameterPoint, T)>) -> ParameterList<T> {
        ParameterList::try_new(values).expect("a test list holds entries")
    }

    fn point(temperature: f32, humidity: f32) -> ParameterPoint {
        ParameterPoint {
            temperature: Parameter::point(temperature),
            humidity: Parameter::point(humidity),
            continentalness: Parameter::point(0.0),
            erosion: Parameter::point(0.0),
            depth: Parameter::point(0.0),
            weirdness: Parameter::point(0.0),
            offset: 0,
        }
    }

    #[test]
    fn quantization_truncates_toward_zero_at_f32_width() {
        assert_eq!(quantize_coord(0.0), 0);
        assert_eq!(quantize_coord(1.0), 10000);
        assert_eq!(quantize_coord(-1.0), -10000);
        assert_eq!(quantize_coord(0.05), 500);
        assert_eq!(quantize_coord(0.266_666_68), 2666);
        assert_eq!(quantize_coord(0.5), 5000);
    }

    #[test]
    fn a_span_measures_only_the_distance_outside_itself() {
        let span = Parameter::span(-0.2, 0.2);
        assert_eq!(span.distance(quantize_coord(-0.2)), 0);
        assert_eq!(span.distance(quantize_coord(0.0)), 0);
        assert_eq!(span.distance(quantize_coord(0.2)), 1);
        assert_eq!(span.distance(quantize_coord(0.3)), 1001);
        assert_eq!(span.distance(quantize_coord(-0.3)), 1000);
    }

    #[test]
    fn spans_that_only_touch_do_not_overlap() {
        let low = Parameter::span(-1.0, 0.7);
        assert!(!low.overlaps(Parameter::span(0.7, 1.0)));
        assert!(low.overlaps(Parameter::span(0.6, 1.0)));
        assert!(Parameter::point(0.0).overlaps(Parameter::point(0.0)));
        assert!(!Parameter::point(0.0).overlaps(Parameter::span(-1.0, 1.0)));
    }

    #[test]
    fn a_union_covers_both_spans() {
        let joined = Parameter::span(-0.5, -0.2).union(Parameter::span(0.1, 0.4));
        assert_eq!(joined, Parameter::span(-0.5, 0.4));
    }

    #[test]
    fn the_offset_is_a_flat_penalty_that_breaks_a_tie() {
        let target = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let plain = point(0.0, 0.0);
        let penalized = ParameterPoint {
            offset: quantize_coord(0.1),
            ..plain
        };
        assert_eq!(plain.fitness(target), 6);
        assert_eq!(penalized.fitness(target), 6 + 1000 * 1000);
        let table = list_of(vec![(penalized, "penalized"), (plain, "plain")]);
        assert_eq!(*table.find_value(target).unwrap(), "plain");
    }

    #[test]
    fn the_nearest_entry_wins_and_ties_go_to_the_earlier_one() {
        let table = list_of(vec![
            (point(-0.5, 0.0), "cold"),
            (point(0.5, 0.0), "warm"),
            (point(0.5, 0.0), "warm duplicate"),
        ]);
        assert_eq!(
            *table
                .find_value(TargetPoint::new(-0.4, 0.0, 0.0, 0.0, 0.0, 0.0))
                .unwrap(),
            "cold"
        );
        assert_eq!(
            *table
                .find_value(TargetPoint::new(0.6, 0.0, 0.0, 0.0, 0.0, 0.0))
                .unwrap(),
            "warm"
        );
    }

    #[test]
    fn every_coordinate_counts_toward_the_fit() {
        let target = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let mut only_weirdness = point(0.0, 0.0);
        only_weirdness.weirdness = Parameter::point(1.0);
        assert_eq!(only_weirdness.fitness(target), 10000 * 10000 + 5);
        let mut only_depth = point(0.0, 0.0);
        only_depth.depth = Parameter::point(1.0);
        assert_eq!(only_depth.fitness(target), 10000 * 10000 + 5);
    }

    #[test]
    fn the_index_agrees_with_a_full_scan() {
        let mut rng = 0x2545F4914F6CDD1Du64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            ((rng >> 11) as f32 / (1u64 << 53) as f32) * 4.0 - 2.0
        };
        let table = list_of(
            (0..400)
                .map(|slot| {
                    let low = next();
                    let high = low + next().abs();
                    (
                        ParameterPoint {
                            temperature: Parameter::span(low.min(high), high.max(low)),
                            humidity: Parameter::point(next()),
                            continentalness: Parameter::point(next()),
                            erosion: Parameter::point(next()),
                            depth: Parameter::point(next()),
                            weirdness: Parameter::point(next()),
                            offset: 0,
                        },
                        slot,
                    )
                })
                .collect(),
        );
        let mut checked = 0;
        let mut cursor = table.cursor();
        for step in 0..2000 {
            let target = TargetPoint::new(next(), next(), next(), next(), next(), next());
            let indexed = if step % 2 == 0 {
                *table.find_value(target).unwrap()
            } else {
                *cursor.find_value(target).unwrap()
            };
            let scanned = *table.find_value_brute_force(target).unwrap();
            if indexed != scanned {
                assert_eq!(
                    table.values[indexed].0.fitness(target),
                    table.values[scanned].0.fitness(target),
                    "the index found a worse entry than the scan"
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 2000);
    }

    #[test]
    fn the_planar_search_answers_the_grouped_search_along_a_walk() {
        let table = crate::overworld_preset::overworld_parameter_list();
        let mut rng = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            ((rng >> 40) as f32 / (1u64 << 24) as f32) * 2.4 - 1.2
        };
        let mut grouped = table.cursor();
        let mut planar = table.cursor();
        let mut point = [0.0f32; 6];
        for step in 0..4000 {
            for value in &mut point {
                *value = if step % 7 == 0 {
                    (next() * 20.0).round() / 20.0
                } else {
                    (*value + next() * 0.02).clamp(-1.2, 1.2)
                };
            }
            let [
                temperature,
                humidity,
                continentalness,
                erosion,
                depth,
                weirdness,
            ] = point;
            let target = TargetPoint::new(
                temperature,
                humidity,
                continentalness,
                erosion,
                depth,
                weirdness,
            );
            assert_eq!(
                planar.find_planar_value(target),
                grouped.find_value(target),
                "step {step}: {target:?}"
            );
        }
    }

    #[test]
    fn a_column_cursor_finds_the_slot_of_the_warm_started_search() {
        let table = crate::overworld_preset::overworld_parameter_list();
        assert!(
            matches!(table.depth_groups, DepthGroups::Grouped(_)),
            "the overworld list has few distinct depths, so the grouped search is on"
        );
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            ((rng >> 11) as f32 / (1u64 << 53) as f32) * 2.4 - 1.2
        };
        let mut cursor = table.cursor();
        let mut last = None;
        let mut grouped = 0;
        for _ in 0..300 {
            let (temperature, humidity, continentalness, erosion, weirdness) =
                (next(), next(), next(), next(), next());
            let mut depths: Vec<f32> = (0..40).map(|step| step as f32 * 0.05 - 0.5).collect();
            depths.push(next());
            depths.push(0.0);
            depths.push(1.0);
            for depth in depths {
                let target = TargetPoint::new(
                    temperature,
                    humidity,
                    continentalness,
                    erosion,
                    depth,
                    weirdness,
                );
                let expected = table.nearest_from(target, &mut last);
                grouped += usize::from(matches!(
                    cursor.clone().grouped_slot(target),
                    ClimateMatch::Unique(_)
                ));
                assert_eq!(cursor.find_slot(target), expected);
            }
        }
        assert!(
            grouped > 10_000,
            "the grouped path answered {grouped} lookups"
        );
    }

    #[test]
    fn a_bound_from_the_previous_column_keeps_every_group_answer() {
        let overworld = &crate::overworld_preset::overworld_parameter_list().values;
        let duplicates = overworld.iter().step_by(7);
        let table = list_of(
            overworld
                .iter()
                .chain(duplicates)
                .map(|(point, _)| (*point, ()))
                .collect(),
        );
        let DepthGroups::Grouped(groups) = &table.depth_groups else {
            panic!("the overworld depths form groups");
        };
        let steps = 25;
        let at = |step: usize| (step % steps) as f32 * 0.1 - 1.2;
        let mut seeds = [None; MAX_DEPTH_GROUPS];
        let mut tied = 0;
        for row in 0..steps {
            for step in 0..steps {
                let column = TargetPoint::new(
                    at(row),
                    at(row + 2 * step),
                    at(step),
                    at(3 * row + step),
                    0.0,
                    at(row * step),
                );
                let unbounded =
                    group_nearest(&table, groups, column, &mut [None; MAX_DEPTH_GROUPS]);
                let bounded = group_nearest(&table, groups, column, &mut seeds);
                assert_eq!(bounded, unbounded, "at row {row}, step {step}");
                tied += unbounded
                    .iter()
                    .flatten()
                    .flatten()
                    .filter(|nearest| matches!(nearest, Nearest::Tied { .. }))
                    .count();
            }
        }
        assert!(
            tied > 50,
            "the duplicated entries tie in {tied} group searches"
        );
    }

    #[test]
    fn a_tie_inside_a_depth_group_keeps_the_warm_started_answer() {
        let at = |temperature: i64| ParameterPoint {
            temperature: Parameter {
                min: temperature,
                max: temperature,
            },
            ..point(0.0, 0.0)
        };
        let table = list_of(vec![(at(-5000), "cold"), (at(5001), "warm")]);
        let target = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(
            table.values[0].0.fitness(target),
            table.values[1].0.fitness(target),
            "the two entries are equally far from the middle"
        );
        for lead in [-0.4, 0.4] {
            let mut cursor = table.cursor();
            let mut last = None;
            for temperature in [lead, 0.0, 0.0] {
                let target = TargetPoint::new(temperature, 0.0, 0.0, 0.0, 0.0, 0.0);
                assert_eq!(
                    cursor.find_slot(target),
                    table.nearest_from(target, &mut last),
                    "after a lead at {lead}"
                );
            }
        }
    }

    #[test]
    fn a_depth_group_overflow_falls_back_to_the_full_search() {
        let far = 3_100_000_000;
        let at = |temperature: i64, depth: i64| ParameterPoint {
            temperature: Parameter {
                min: temperature,
                max: temperature,
            },
            depth: Parameter {
                min: depth,
                max: depth,
            },
            ..point(0.0, 0.0)
        };
        for (near, outlier) in [(at(0, 100), at(0, far)), (at(100, 100), at(far, 100))] {
            let mut values = vec![(at(0, 0), 0); 19];
            values.push((near, 19));
            values.push((outlier, 20));
            let table = list_of(values);
            let target = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            let mut cursor = table.cursor();
            let mut last = None;
            for _ in 0..2 {
                assert_eq!(
                    cursor.find_slot(target),
                    table.nearest_from(target, &mut last),
                    "the outlier is pruned by the full search"
                );
            }
        }
    }

    #[test]
    fn entries_at_the_edge_of_the_exact_range_keep_the_checked_answer() {
        let edge = EXACT_REACH;
        let at = |temperature: i64, depth: i64| ParameterPoint {
            temperature: Parameter {
                min: temperature,
                max: temperature,
            },
            depth: Parameter {
                min: depth,
                max: depth,
            },
            erosion: Parameter {
                min: -edge,
                max: edge,
            },
            ..point(0.0, 0.0)
        };
        let mut values: Vec<(ParameterPoint, usize)> = (0..40)
            .map(|slot| (at(edge - slot as i64 * 3, 0), slot))
            .collect();
        values.push((at(-edge, 5), 40));
        values.push((at(edge + 1, 0), 41));
        let table = list_of(values);
        assert!(
            matches!(table.depth_groups, DepthGroups::Grouped(_)),
            "the grouped search is on"
        );
        let mut cursor = table.cursor();
        let mut last = None;
        for temperature in [-edge, -edge + 1, 0, edge - 100, edge, edge + 1] {
            for erosion in [-edge, 0, edge] {
                let target = TargetPoint {
                    temperature,
                    erosion,
                    ..TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
                };
                assert_eq!(
                    cursor.find_slot(target),
                    table.nearest_from(target, &mut last),
                    "at temperature {temperature}, erosion {erosion}"
                );
            }
        }
    }

    #[test]
    fn an_entry_far_outside_the_climate_range_still_yields_a_value() {
        let hot = ParameterPoint {
            temperature: Parameter::point(1e6),
            ..point(0.0, 0.0)
        };
        let cold = ParameterPoint {
            temperature: Parameter::point(-1e6),
            ..point(0.0, 0.0)
        };
        let origin = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let far = TargetPoint::new(f32::MAX, 0.0, 0.0, 0.0, 0.0, 0.0);
        for (values, target, expected) in [
            (
                vec![(hot, "hot"), (point(0.1, 0.0), "near")],
                origin,
                "near",
            ),
            (vec![(hot, "hot"), (cold, "cold")], origin, "hot"),
            (vec![(point(0.0, 0.0), "only")], far, "only"),
        ] {
            let table = list_of(values);
            assert_eq!(table.find_value(target), Some(&expected));
            assert_eq!(table.cursor().find_value(target), Some(&expected));
        }
    }

    #[test]
    fn a_parsed_entry_matches_a_built_one() {
        let parsed: ClimateParameters = serde_json::from_str(
            r#"{"temperature":[-0.45,-0.15],"humidity":0.0,"continentalness":[-0.11,0.55],
                "erosion":[-0.375,0.05],"depth":0.0,"weirdness":[-1.0,-0.78],"offset":0.0}"#,
        )
        .unwrap();
        let built = ParameterPoint {
            temperature: Parameter::span(-0.45, -0.15),
            humidity: Parameter::point(0.0),
            continentalness: Parameter::span(-0.11, 0.55),
            erosion: Parameter::span(-0.375, 0.05),
            depth: Parameter::point(0.0),
            weirdness: Parameter::span(-1.0, -0.78),
            offset: 0,
        };
        assert_eq!(ParameterPoint::from(&parsed), built);
    }
}
