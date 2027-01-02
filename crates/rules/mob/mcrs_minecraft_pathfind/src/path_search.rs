use crate::GroundEvaluator;
use crate::targets;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_voxel::BlockPos;

pub struct PathSearch<'e, 'a, 'w, W: CollisionWorld + 'w> {
    evaluator: &'e mut GroundEvaluator<'a, 'w, W>,
    start: BlockPos,
    limits: SearchLimits,
    reach: u32,
    popped: usize,
    stopped_at_length: bool,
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
        if !evaluator.region.contains_node(at) {
            return None;
        }
        let scratch = &mut evaluator.scratch;
        let heuristic = scratch.targets.heuristic(at, start);
        let node = scratch.node_mut(start)?;
        node.g = 0.0;
        node.h = heuristic;
        node.f = heuristic;
        scratch.open.insert(&mut scratch.nodes, start);
        scratch.start = Some(start);
        let mut search = Self {
            evaluator,
            start: at,
            limits,
            reach,
            popped: 0,
            stopped_at_length: false,
        };
        search.run();
        Some(search)
    }

    #[must_use]
    pub fn popped(&self) -> usize {
        self.popped
    }

    fn run(&mut self) {
        let budget = self.limits.budget.saturating_sub(1);
        while self.evaluator.scratch.reached.is_none()
            && self.popped < budget
            && !self.evaluator.scratch.open.is_empty()
        {
            self.popped = self.popped.saturating_add(1);
            self.expand();
        }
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
            scratch.reached = Some(id);
            return;
        }
        if targets::distance(at, self.start) >= self.limits.length {
            self.stopped_at_length = true;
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
            if node.walked < self.limits.length
                && (node.heap_index.is_none() || tentative < node.g)
                && self.evaluator.region.contains_node(node.position)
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
        let length = self.limits.length;
        let left_out = |node: &Node| !node.closed && node.walked >= length;
        if self.stopped_at_length || !scratch.open.is_empty() || scratch.nodes.iter().any(left_out)
        {
            PathStatus::SearchLimit
        } else {
            PathStatus::NoWay
        }
    }

    pub fn write_path<'p>(&self, path: &'p mut Path) -> Option<&'p Path> {
        path.clear();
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
    PathSearch::new(evaluator, targets, reach, limits)?.write_path(path)
}

#[derive(Clone, Copy, Debug)]
pub struct SearchLimits {
    pub length: f32,
    pub budget: usize,
}
