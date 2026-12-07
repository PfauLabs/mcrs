use crate::{GroundEvaluator, MobFlags, NodeId};
use glam::DVec3;
use mcrs_minecraft_collision_shape::{Aabb, PathType};
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_voxel::BlockPos;

impl<W: CollisionWorld> GroundEvaluator<'_, '_, W> {
    pub fn neighbours(&mut self, id: NodeId, out: &mut [Option<NodeId>; 8]) {
        out.fill(None);
        let Some(node) = self.scratch.node(id) else {
            return;
        };
        let (at, malus) = (node.position, node.malus);
        let kind = self.mob_path_type(at);
        let floor = self.floor(at);
        let above = self.mob_path_type(at.offset(0, 1, 0));
        let jump = if kind != PathType::Sticky && self.mob.path.malus.get(above) >= 0.0 {
            self.mob.step_height.max(1.0).floor() as i32
        } else {
            0
        };
        let sides = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let candidates =
            sides.map(|side| self.probe(at.offset(side.0, 0, side.1), jump, floor, side, kind));
        let mut accepted = candidates
            .into_iter()
            .filter(|candidate| {
                candidate
                    .and_then(|id| self.scratch.node(id))
                    .is_some_and(|node| !node.closed && (node.malus >= 0.0 || malus < 0.0))
            })
            .flatten();
        for slot in out.iter_mut().take(4) {
            *slot = accepted.next();
        }
        let mut count = out.iter().flatten().count();
        for index in 0..4 {
            let Some((&side, &other)) = sides.get(index).zip(sides.get((index + 1) % 4)) else {
                continue;
            };
            let pair = candidates
                .get(index)
                .copied()
                .flatten()
                .zip(candidates.get((index + 1) % 4).copied().flatten());
            if !self.diagonal(at, pair) {
                continue;
            }
            let candidate = self.probe(
                at.offset(side.0 + other.0, 0, side.1 + other.1),
                jump,
                floor,
                side,
                kind,
            );
            if candidate
                .and_then(|id| self.scratch.node(id))
                .is_some_and(|n| !n.closed && n.kind != PathType::WalkableDoor && n.malus >= 0.0)
                && let Some(slot) = out.get_mut(count)
            {
                *slot = candidate;
                count = count.saturating_add(1);
            }
        }
    }
    fn diagonal(&self, at: BlockPos, pair: Option<(NodeId, NodeId)>) -> bool {
        let Some((a, b)) = pair.and_then(|(a, b)| self.scratch.node(a).zip(self.scratch.node(b)))
        else {
            return false;
        };
        let narrow_fences =
            self.mob.path.width < 0.5 && a.kind == PathType::Fence && b.kind == PathType::Fence;
        [a, b].into_iter().all(|n| {
            n.position.y <= at.y
                && n.kind != PathType::WalkableDoor
                && (self.mob.path.width <= 1.0 || n.malus <= 0.0)
                && (n.position.y < at.y || n.malus >= 0.0 || narrow_fences)
        })
    }
    pub(crate) fn probe(
        &mut self,
        mut at: BlockPos,
        mut jump: i32,
        floor: f64,
        side: (i32, i32),
        from: PathType,
    ) -> Option<NodeId> {
        let start_y = at.y;
        let id = loop {
            if self.floor(at) - floor > 1.125_f64.max(f64::from(self.mob.step_height)) {
                return None;
            }
            let kind = self.mob_path_type(at);
            let mut candidate =
                (self.mob.path.malus.get(kind) >= 0.0).then(|| self.accept(at, kind));
            if partial(from) && candidate.is_some() && self.sweep(at) {
                candidate = None;
            }
            if kind == PathType::Walkable {
                break candidate?;
            }
            if candidate.is_none()
                && jump > 0
                && (kind != PathType::Fence
                    || self.mob.path.flags.contains(MobFlags::WALK_OVER_FENCES))
                && !matches!(
                    kind,
                    PathType::UnpassableRail | PathType::DropDown | PathType::PowderSnow
                )
            {
                let next = at.offset(0, 1, 0);
                if next.y <= at.y {
                    return None;
                }
                at = next;
                jump = jump.saturating_sub(1);
                continue;
            }
            if kind == PathType::Water && !self.mob.path.flags.contains(MobFlags::FLOAT) {
                let mut below = at.below();
                while below.y > self.region.min_y && self.mob_path_type(below) == PathType::Water {
                    candidate = (self.mob.path.malus.get(PathType::Water) >= 0.0)
                        .then(|| self.accept(below, PathType::Water));
                    below = below.below();
                }
            } else if kind == PathType::Open {
                break self.fall(at);
            } else if partial(kind) && candidate.is_none() {
                let id = self.scratch.at(at);
                if let Some(node) = self.scratch.node_mut(id) {
                    node.kind = kind;
                    node.malus = kind.default_malus();
                    node.closed = true;
                }
                candidate = Some(id);
            }
            break candidate?;
        };
        while at.y > start_y {
            at = at.below();
            self.step_up(at, id, side)?;
        }
        Some(id)
    }
    fn accept(&mut self, at: BlockPos, kind: PathType) -> NodeId {
        let id = self.scratch.at(at);
        if let Some(node) = self.scratch.node_mut(id) {
            node.kind = kind;
            node.malus = node.malus.max(self.mob.path.malus.get(kind));
        }
        id
    }
    fn step_up(&mut self, at: BlockPos, id: NodeId, side: (i32, i32)) -> Option<NodeId> {
        let node = self.scratch.node(id)?;
        if self.mob.path.width >= 1.0 || !matches!(node.kind, PathType::Open | PathType::Walkable) {
            return Some(id);
        }
        let result = node.position;
        let cx = f64::from(at.x) - f64::from(side.0) + 0.5;
        let cz = f64::from(at.z) - f64::from(side.1) + 0.5;
        let half = f64::from(self.mob.path.width) / 2.0;
        let f1 = self.floor(BlockPos::from(DVec3::new(cx, f64::from(at.y) + 1.0, cz)));
        let f2 = self.floor(result);
        let bounds = Aabb::new(
            DVec3::new(cx - half, f1 + 0.001, cz - half),
            DVec3::new(
                cx + half,
                f64::from(self.mob.path.height) + f2 - 0.002,
                cz + half,
            ),
        );
        (!self.collides(bounds)).then_some(id)
    }
    fn fall(&mut self, at: BlockPos) -> NodeId {
        let mut below = at;
        while below.y > self.region.min_y {
            below = below.below();
            if i64::from(at.y) - i64::from(below.y) > i64::from(self.mob.fall_limit) {
                return self.blocked(below);
            }
            let kind = self.mob_path_type(below);
            if kind == PathType::Open {
                continue;
            }
            return if self.mob.path.malus.get(kind) >= 0.0 {
                self.accept(below, kind)
            } else {
                self.blocked(below)
            };
        }
        self.blocked(at)
    }
    fn blocked(&mut self, at: BlockPos) -> NodeId {
        let id = self.scratch.at(at);
        if let Some(node) = self.scratch.node_mut(id) {
            node.kind = PathType::Blocked;
            node.malus = -1.0;
        }
        id
    }
    fn sweep(&mut self, at: BlockPos) -> bool {
        let size = self.mob.bounds.size();
        let position = self.mob.entity.position;
        let mut delta = DVec3::new(
            f64::from(at.x) - position.x + size.x / 2.0,
            f64::from(at.y) - position.y + size.y / 2.0,
            f64::from(at.z) - position.z + size.z / 2.0,
        );
        let distance = (delta.x * delta.x + delta.y * delta.y + delta.z * delta.z).sqrt();
        let steps = (distance / ((size.x + size.y + size.z) / 3.0)).ceil() as i32;
        if steps == 0 {
            return false;
        }
        delta *= f64::from(1.0_f32 / steps as f32);
        let mut bounds = self.mob.bounds;
        (0..steps).any(|_| {
            bounds = bounds.translate(delta);
            self.collides(bounds)
        })
    }
}
#[must_use]
fn partial(kind: PathType) -> bool {
    matches!(
        kind,
        PathType::Fence | PathType::DoorWoodClosed | PathType::DoorIronClosed
    )
}
