use crate::fall_limit::SAFE_FALL;
use crate::region_world::RegionWorld;
use crate::{PathFlags, PathInputs, PathQueries, SearchRegion, SearchScratch, SectionCache};
use glam::DVec3;
use mcrs_minecraft_collision_query::{NoEntities, Tables, View};
use mcrs_minecraft_collision_shape::{Aabb, BlockFlags, PathType, Shape, StateCollision};
use mcrs_minecraft_collision_world::{CollisionWorld, QueryEntity};
use mcrs_minecraft_path::NodeId;
use mcrs_voxel::{BlockPos, SectionPos};

pub struct GroundEvaluator<'a, 'w, W: CollisionWorld + 'w> {
    pub(crate) world: &'w W,
    pub(crate) tables: &'a Tables,
    pub(crate) mob: &'a MobInputs,
    pub(crate) region: &'a SearchRegion,
    pub(crate) scratch: &'a mut SearchScratch,
    pub(crate) sections: SectionCache<W::Section<'w>>,
}
impl<'a, 'w, W: CollisionWorld> GroundEvaluator<'a, 'w, W> {
    pub fn new(
        world: &'w W,
        tables: &'a Tables,
        mob: &'a MobInputs,
        region: &'a SearchRegion,
        scratch: &'a mut SearchScratch,
    ) -> Option<Self> {
        if !mob.entity.position.is_finite()
            || !mob.bounds.min.is_finite()
            || !mob.bounds.max.is_finite()
            || !mob.bounds.size().is_finite()
            || mob.bounds.size().min_element() <= 0.0
            || !mob.step_height.is_finite()
            || mob.step_height < 0.0
            || mob.fall_limit < 0
            || region.min_y > region.max_y
        {
            return None;
        }
        scratch.clear();
        let mut sections = SectionCache::default();
        PathQueries::new(
            world,
            &tables.collision,
            &mob.path,
            region,
            &mut scratch.paths,
            &mut sections,
        )?;
        Some(Self {
            world,
            tables,
            mob,
            region,
            scratch,
            sections,
        })
    }
    pub(crate) fn queries(&mut self) -> PathQueries<'_, 'w, W> {
        PathQueries {
            world: self.world,
            table: &self.tables.collision,
            mob: &self.mob.path,
            region: self.region,
            scratch: &mut self.scratch.paths,
            sections: &mut self.sections,
        }
    }
    pub(crate) fn state(&mut self, at: BlockPos) -> StateCollision {
        self.queries().state(at)
    }
    pub(crate) fn mob_path_type(&mut self, at: BlockPos) -> PathType {
        self.queries().mob_path_type(at)
    }
    pub fn start(&mut self) -> NodeId {
        let mut at = self.mob.path.block_position;
        if self.mob.path.flags.contains(PathFlags::WATER_SURFACE) && self.mob.in_floatable_fluid {
            if self.state(at).flags.contains(BlockFlags::WATER) {
                while let Some(y) = at.y.checked_add(1) {
                    let next = BlockPos::new(at.x, y, at.z);
                    if !self.state(next).flags.contains(BlockFlags::WATER) {
                        break;
                    }
                    at = next;
                }
            } else {
                at.y = at.y.saturating_sub(1);
            }
        } else if self.mob.on_ground {
            at.y = (self.mob.entity.position.y + 0.5).floor() as i32;
        } else {
            let top = (self.mob.entity.position.y + 1.0).floor() as i32;
            if top > self.region.min_y {
                at.y = top.min(self.region.max_y.saturating_add(1));
                while at.y > self.region.min_y.saturating_add(1) {
                    let below = self.state(at.below());
                    if !below.flags.contains(BlockFlags::AIR) && self.shape(below).is_some() {
                        break;
                    }
                    at = at.below();
                }
            }
        }
        if !self.can_start(at) {
            let bounds = self.mob.bounds;
            for corner in [
                bounds.min,
                DVec3::new(bounds.min.x, 0.0, bounds.max.z),
                DVec3::new(bounds.max.x, 0.0, bounds.min.z),
                bounds.max,
            ] {
                let corner = BlockPos::new(corner.x.floor() as i32, at.y, corner.z.floor() as i32);
                if self.can_start(corner) {
                    at = corner;
                    break;
                }
            }
        }
        let kind = self.mob_path_type(at);
        let id = self.scratch.at(at);
        if let Some(node) = self.scratch.node_mut(id) {
            node.kind = kind;
            node.malus = self.mob.path.malus.get(kind);
        }
        id
    }
    fn can_start(&mut self, at: BlockPos) -> bool {
        let kind = self.mob_path_type(at);
        kind != PathType::Open && self.mob.path.malus.get(kind) >= 0.0
    }
    pub(crate) fn floor(&mut self, at: BlockPos) -> f64 {
        if self.mob.path.flags.contains(PathFlags::WATER_SURFACE)
            && self.state(at).flags.contains(BlockFlags::WATER)
        {
            f64::from(at.y) + 0.5
        } else {
            let below = self.state(at.below());
            f64::from(at.y) - 1.0 + self.tables.collision.top_without_context(below.class)
        }
    }
    fn shape(&self, state: StateCollision) -> Option<&'a Shape> {
        self.tables.collision.shape_without_context(state.class)
    }
}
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
                    || self.mob.path.flags.contains(PathFlags::WALK_OVER_FENCES))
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
            if kind == PathType::Water && !self.mob.path.flags.contains(PathFlags::WATER_SURFACE) {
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

#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct MobInputs {
    pub entity: QueryEntity,
    pub bounds: Aabb,
    pub on_ground: bool,
    pub in_floatable_fluid: bool,
    pub path: PathInputs,
    pub step_height: f32,
    pub fall_limit: i32,
}
impl MobInputs {
    #[must_use]
    pub fn new(entity: QueryEntity, bounds: Aabb, width: f32, height: f32) -> Self {
        Self {
            path: PathInputs::new(entity.position.into(), width, height),
            entity,
            bounds,
            on_ground: false,
            in_floatable_fluid: false,
            step_height: 0.6,
            fall_limit: SAFE_FALL,
        }
    }
}
impl<W: CollisionWorld> GroundEvaluator<'_, '_, W> {
    pub(crate) fn collides(&mut self, bounds: Aabb) -> bool {
        let key = [
            bounds.min.x.to_bits(),
            bounds.min.y.to_bits(),
            bounds.min.z.to_bits(),
            bounds.max.x.to_bits(),
            bounds.max.y.to_bits(),
            bounds.max.z.to_bits(),
        ];
        if let Some(&hit) = self.scratch.collisions.get(&key) {
            return hit;
        }
        let low = BlockPos::from(bounds.min - glam::DVec3::splat(1.000_000_1));
        let high = BlockPos::from(bounds.max + glam::DVec3::splat(1.000_000_1));
        for x in (low.x >> 4)..=(high.x >> 4) {
            for y in (low.y >> 4)..=(high.y >> 4) {
                for z in (low.z >> 4)..=(high.z >> 4) {
                    self.sections.load(self.world, SectionPos::new(x, y, z));
                }
            }
        }
        let mut entities = core::mem::take(&mut self.scratch.entities);
        let world = RegionWorld {
            world: self.world,
            region: self.region,
            sections: &self.sections,
        };
        let hit = mcrs_minecraft_collision_query::intersects(
            View::new(&world, &NoEntities, self.tables),
            &self.mob.entity,
            bounds,
            &mut entities,
        );
        self.scratch.entities = entities;
        self.scratch.collisions.insert(key, hit);
        hit
    }
}
