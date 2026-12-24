use crate::GroundEvaluator;
use crate::targets;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_path::NodeId;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchStatus {
    Pending,
    Complete,
}

pub struct PathSearch<'e, 'a, 'w, W: CollisionWorld + 'w> {
    evaluator: &'e mut GroundEvaluator<'a, 'w, W>,
    start: BlockPos,
    limits: SearchLimits,
    reach: u32,
    popped: usize,
    status: SearchStatus,
    reach_of_search: ReachOfSearch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReachOfSearch {
    Whole,
    Cut,
}

impl<'e, 'a, 'w, W: CollisionWorld> PathSearch<'e, 'a, 'w, W> {
    pub fn new(
        evaluator: &'e mut GroundEvaluator<'a, 'w, W>,
        targets: &[BlockPos],
        reach: u32,
        limits: SearchLimits,
    ) -> Option<Self> {
        if targets.is_empty() || !limits.length.is_finite() || limits.length < 0.0 {
            return None;
        }
        evaluator.scratch.clear();
        evaluator.scratch.targets.set(targets);
        let start = evaluator.start();
        let at = evaluator.scratch.node(start)?.position;
        if !evaluator.region.contains(at) {
            return None;
        }
        let scratch = &mut evaluator.scratch;
        let heuristic = scratch.targets.heuristic(at, start);
        let node = scratch.node_mut(start)?;
        node.g = 0.0;
        node.h = heuristic;
        node.f = heuristic;
        scratch.open.insert(&mut scratch.nodes, start);
        Some(Self {
            evaluator,
            start: at,
            limits,
            reach,
            popped: 0,
            status: SearchStatus::Pending,
            reach_of_search: ReachOfSearch::Whole,
        })
    }

    #[must_use]
    pub fn popped(&self) -> usize {
        self.popped
    }

    pub fn advance(&mut self, pop_limit: usize) -> SearchStatus {
        let budget = self.limits.budget.saturating_sub(1);
        let mut used = 0;
        while self.status == SearchStatus::Pending
            && self.popped < budget
            && used < pop_limit
            && !self.evaluator.scratch.open.is_empty()
        {
            self.popped = self.popped.saturating_add(1);
            used = used.saturating_add(1);
            self.expand();
        }
        if self.popped >= budget || self.evaluator.scratch.open.is_empty() {
            self.status = SearchStatus::Complete;
        }
        self.status
    }

    fn expand(&mut self) {
        let scratch = &mut self.evaluator.scratch;
        let Some(id) = scratch.open.pop(&mut scratch.nodes) else {
            return;
        };
        let Some(node) = scratch.node_mut(id) else {
            return;
        };
        node.closed = true;
        let at = node.position;
        let walked = node.walked;
        let cost = node.g;
        if scratch.targets.mark_reached(at, self.reach) {
            self.status = SearchStatus::Complete;
            return;
        }
        if targets::distance(at, self.start) >= self.limits.length {
            self.reach_of_search = ReachOfSearch::Cut;
            return;
        }
        let mut neighbours = [None; 8];
        self.evaluator.neighbours(id, &mut neighbours);
        for neighbour in neighbours.into_iter().flatten() {
            let scratch = &mut self.evaluator.scratch;
            let Some(node) = scratch.nodes.get_mut(neighbour.index()) else {
                continue;
            };
            let distance = targets::distance(at, node.position);
            node.walked = walked + distance;
            let tentative = cost + distance + node.malus;
            if node.walked >= self.limits.length {
                if node.heap_index.is_none() {
                    scratch.too_long.push(neighbour);
                }
            } else if (node.heap_index.is_none() || tentative < node.g)
                && self.evaluator.region.contains(node.position)
            {
                node.previous = Some(id);
                node.g = tentative;
                node.h = scratch.targets.heuristic(node.position, neighbour) * 1.5_f32;
                let key = node.g + node.h;
                if node.heap_index.is_some() {
                    scratch.open.change_key(&mut scratch.nodes, neighbour, key);
                } else {
                    node.f = key;
                    scratch.open.insert(&mut scratch.nodes, neighbour);
                }
            }
        }
    }

    fn partial_status(&self) -> PathStatus {
        let scratch = &self.evaluator.scratch;
        let left_out = |id: &NodeId| scratch.node(*id).is_some_and(|node| !node.closed);
        if self.reach_of_search == ReachOfSearch::Cut
            || !scratch.open.is_empty()
            || scratch.too_long.iter().any(left_out)
        {
            PathStatus::SearchLimit
        } else {
            PathStatus::NoWay
        }
    }

    pub fn write_path<'p>(&self, path: &'p mut Path) -> Option<&'p Path> {
        path.clear();
        if self.status != SearchStatus::Complete {
            return None;
        }
        let scratch = &self.evaluator.scratch;
        let target = scratch.targets.select(&scratch.nodes)?;
        let mut id = target.best;
        while let Some(current) = id {
            let node = scratch.node(current)?;
            path.nodes.push(node.clone());
            id = node.previous;
        }
        path.nodes.reverse();
        path.target = target.position;
        path.reach = self.reach;
        path.status = if target.reached {
            PathStatus::Reached
        } else {
            self.partial_status()
        };
        Some(path)
    }
}

pub fn find_path<'p, W: CollisionWorld>(
    evaluator: &mut GroundEvaluator<'_, '_, W>,
    targets: &[BlockPos],
    reach: u32,
    limits: SearchLimits,
    path: &'p mut Path,
) -> Option<&'p Path> {
    path.clear();
    let mut search = PathSearch::new(evaluator, targets, reach, limits)?;
    search.advance(usize::MAX);
    search.write_path(path)
}

#[derive(Clone, Copy, Debug)]
pub struct SearchLimits {
    pub length: f32,
    pub budget: usize,
}
