use crate::{BodyFlags, ControlInput, PathEnd};
use core::mem;
use glam::DVec3;
use mcrs_minecraft_collision_shape::PathType;
use mcrs_minecraft_path::{Node, Path, PathStatus};
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Follower {
    path: Path,
    speed_modifier: f32,
    ticks: u64,
    stuck: StuckCheck,
    timeout: Timeout,
    leg_start: DVec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StuckCheck {
    tick: u64,
    position: DVec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Timeout {
    node: Option<BlockPos>,
    time: u64,
    timer: u64,
    limit: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FollowerStep {
    pub wanted: Option<Wanted>,
    pub ended: Option<PathEnd>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub position: DVec3,
    pub speed_modifier: f32,
}

pub(crate) const STUCK_TICKS: u64 = 100;
const OFF_PATH: f64 = 1.0;

impl Follower {
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.path.next < self.path.nodes.len()
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.is_running().then_some(&self.path)
    }

    pub(crate) fn stuck_countdown(&self) -> u64 {
        STUCK_TICKS.saturating_sub(self.ticks.saturating_sub(self.stuck.tick))
    }

    pub fn accept(
        &mut self,
        mut result: PathResult<'_>,
        speed_modifier: f32,
        input: &ControlInput,
        is_cauldron: impl Fn(BlockPos) -> bool,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
    ) -> PathAcceptance {
        if let PathResult::Search(path) = &mut result {
            raise_cauldrons(path, is_cauldron);
        }
        let outcome = acceptance(&self.path, &result);
        if matches!(result, PathResult::NoPathToEntity) {
            return outcome;
        }
        if outcome == PathAcceptance::Dropped {
            self.drop_path();
            return outcome;
        }
        if let PathResult::Search(path) = result {
            if outcome == PathAcceptance::Changed {
                mem::swap(&mut self.path, path);
            } else {
                self.path.target = path.target;
                self.path.reach = path.reach;
                self.path.status = path.status;
            }
        }
        if outcome == PathAcceptance::Changed {
            self.leg_start = input.position;
            self.start_path(temporary_position(input, has_floatable_fluid));
        }
        self.speed_modifier = speed_modifier;
        outcome
    }

    #[must_use]
    pub(crate) fn leads_to(&self, target: BlockPos, reach: u32) -> bool {
        self.path.target == target && self.path.reach <= reach
            || self.path.status == PathStatus::Reached
                && self.path.nodes.last().is_some_and(|end| {
                    end.position
                        .checked_manhattan_distance(*target)
                        .is_some_and(|distance| distance <= reach)
                })
    }

    pub(crate) fn is_off_path(&self, position: DVec3, width: f32) -> bool {
        let Some(node) = self.path.nodes.get(self.path.next) else {
            return false;
        };
        let start = self.leg_start;
        let end = node_point(node.position, width);
        let leg = (end - start).with_y(0.0);
        let along = (position - start).with_y(0.0);
        let length = leg.length_squared();
        let share = if length > 0.0 {
            (along.dot(leg) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        along.distance_squared(leg * share) > OFF_PATH * OFF_PATH
            || position.y > start.y.max(end.y) + OFF_PATH
            || position.y < start.y.min(end.y) - OFF_PATH
    }

    pub(crate) const fn status(&self) -> PathStatus {
        self.path.status
    }

    pub(crate) fn set_speed_modifier(&mut self, speed_modifier: f32) {
        self.speed_modifier = speed_modifier;
    }

    pub fn step(
        &mut self,
        input: &ControlInput,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
        floor_level: impl Fn(BlockPos) -> Option<f64>,
    ) -> FollowerStep {
        self.ticks = self.ticks.saturating_add(1);
        let Some(node) = self.path.nodes.get(self.path.next) else {
            return FollowerStep::default();
        };
        let temporary = temporary_position(input, has_floatable_fluid);
        let can_update = input.flags.contains(BodyFlags::ON_GROUND)
            || input.flags.contains(BodyFlags::IN_LIQUID)
            || input.flags.contains(BodyFlags::PASSENGER);
        let advance = if can_update {
            close_to_node(input, node.position) || self.cuts_corner(temporary)
        } else {
            let block = BlockPos::from(input.position);
            let point = BlockPos::from(node_point(node.position, input.body.width));
            temporary.y > f64::from(node.position.y) && block.x == point.x && block.z == point.z
        };
        if advance {
            self.path.next = self.path.next.saturating_add(1);
            self.reset_stuck(temporary);
            self.leg_start = input.position;
            if !self.is_running() {
                return self.end(PathEnd::Done);
            }
        }
        if can_update {
            if self.ticks.saturating_sub(self.stuck.tick) > STUCK_TICKS {
                let reach = stuck_reach(input.speed);
                let moved = temporary.distance_squared(self.stuck.position);
                self.reset_stuck(temporary);
                if moved < reach * reach {
                    return self.end(PathEnd::Stuck);
                }
            }
            if self.timed_out(input, temporary) {
                self.timeout = Timeout::default();
                return self.end(PathEnd::TimedOut);
            }
        }
        let wanted = self.path.nodes.get(self.path.next).map(|node| {
            let point = node_point(node.position, input.body.width);
            Wanted {
                position: DVec3::new(
                    point.x,
                    floor_level(BlockPos::from(point)).unwrap_or(point.y),
                    point.z,
                ),
                speed_modifier: self.speed_modifier,
            }
        });
        FollowerStep {
            wanted,
            ended: None,
        }
    }

    fn cuts_corner(&self, position: DVec3) -> bool {
        let mut nodes = self.path.nodes.iter().skip(self.path.next);
        let Some(node) = nodes.next() else {
            return false;
        };
        if matches!(
            node.kind,
            PathType::FireInNeighbor | PathType::DamagingInNeighbor | PathType::WalkableDoor
        ) {
            return false;
        }
        let Some(after) = nodes.next() else {
            return false;
        };
        let toward = node.position.bottom_centre() - position;
        let beyond = after.position.bottom_centre() - position;
        let distance = toward.length_squared();
        distance < 4.0
            && (beyond.length_squared() < distance || distance < 0.5)
            && normalized(beyond).dot(normalized(toward)) < 0.0
    }

    fn timed_out(&mut self, input: &ControlInput, position: DVec3) -> bool {
        let Some(node) = self.path.nodes.get(self.path.next) else {
            return false;
        };
        let node = node.position;
        let time = input.tick;
        if self.timeout.node == Some(node) {
            self.timeout.timer = self
                .timeout
                .timer
                .saturating_add(time.saturating_sub(self.timeout.time));
        } else {
            self.timeout.node = Some(node);
            self.timeout.timer = 0;
            let distance = position.distance(node.bottom_centre());
            let speed = f64::from(input.speed);
            self.timeout.limit = if speed > 0.0 {
                distance / speed * 20.0
            } else {
                0.0
            };
        }
        self.timeout.time = time;
        self.timeout.limit > 0.0 && self.timeout.timer as f64 > 3.0 * self.timeout.limit
    }

    fn reset_stuck(&mut self, position: DVec3) {
        self.stuck = StuckCheck {
            tick: self.ticks,
            position,
        };
    }

    fn start_path(&mut self, position: DVec3) {
        self.reset_stuck(position);
        self.timeout = Timeout::default();
    }

    pub(crate) fn drop_path(&mut self) {
        self.path.next = self.path.nodes.len();
    }

    fn end(&mut self, end: PathEnd) -> FollowerStep {
        self.drop_path();
        FollowerStep {
            wanted: None,
            ended: Some(end),
        }
    }
}

pub(crate) fn stuck_reach(speed: f32) -> f64 {
    let scale = if speed >= 1.0 { speed } else { speed * speed };
    f64::from(scale * STUCK_TICKS as f32 * 0.25)
}

fn temporary_position(
    input: &ControlInput,
    has_floatable_fluid: impl Fn(BlockPos) -> bool,
) -> DVec3 {
    let position = input.position;
    let block = BlockPos::from(position);
    let mut y = (position.y + 0.5).floor();
    if input.flags.contains(BodyFlags::CAN_FLOAT) && has_floatable_fluid(block) {
        y = f64::from(block.y);
        for offset in 1..=16 {
            let Some(next_y) = block.y.checked_add(offset) else {
                break;
            };
            if !has_floatable_fluid(BlockPos::new(block.x, next_y, block.z)) {
                y = f64::from(next_y);
                break;
            }
        }
    }
    DVec3::new(position.x, y, position.z)
}

fn node_point(node: BlockPos, width: f32) -> DVec3 {
    let offset = f64::from((width + 1.0) as i32) * 0.5;
    DVec3::new(
        f64::from(node.x) + offset,
        f64::from(node.y),
        f64::from(node.z) + offset,
    )
}

#[must_use]
pub fn waypoint_distance(width: f32) -> f32 {
    if width > 0.75 {
        width / 2.0
    } else {
        0.75 - width / 2.0
    }
}

fn close_to_node(input: &ControlInput, node: BlockPos) -> bool {
    let limit = f64::from(waypoint_distance(input.body.width));
    let position = input.position;
    (position.x - (f64::from(node.x) + 0.5)).abs() < limit
        && (position.z - (f64::from(node.z) + 0.5)).abs() < limit
        && (position.y - f64::from(node.y)).abs() < 1.0
}

fn normalized(vector: DVec3) -> DVec3 {
    let length = vector.length();
    if length < f64::from(1.0e-5_f32) {
        DVec3::ZERO
    } else {
        vector / length
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathAcceptance {
    Changed,
    Same,
    Dropped,
}

#[must_use]
fn acceptance(current: &Path, result: &PathResult<'_>) -> PathAcceptance {
    match result {
        PathResult::NoPathToEntity => PathAcceptance::Same,
        PathResult::NoPath => PathAcceptance::Dropped,
        PathResult::Current => {
            if current.next < current.nodes.len() {
                PathAcceptance::Same
            } else {
                PathAcceptance::Dropped
            }
        }
        PathResult::Search(result) => nodes_acceptance(current, &result.nodes, result.next),
    }
}

#[must_use]
fn nodes_acceptance(current: &Path, nodes: &[Node], next: usize) -> PathAcceptance {
    if next >= nodes.len() {
        PathAcceptance::Dropped
    } else if current.next < current.nodes.len()
        && current.nodes.len() == nodes.len()
        && current
            .nodes
            .iter()
            .zip(nodes)
            .all(|(a, b)| a.position == b.position)
    {
        PathAcceptance::Same
    } else {
        PathAcceptance::Changed
    }
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub enum PathResult<'p> {
    Search(&'p mut Path),
    Current,
    NoPath,
    NoPathToEntity,
}

fn raise_cauldrons(path: &mut Path, is_cauldron: impl Fn(BlockPos) -> bool) {
    let mut nodes = path.nodes.as_mut_slice();
    while let Some((node, rest)) = nodes.split_first_mut() {
        if is_cauldron(node.position) {
            let old_y = node.position.y;
            let Some(y) = old_y.checked_add(1) else {
                path.nodes.clear();
                path.next = 0;
                return;
            };
            node.position.y = y;
            if let Some(next) = rest.first_mut()
                && old_y >= next.position.y
            {
                let position = BlockPos::new(next.position.x, y, next.position.z);
                *next = node.clone();
                next.position = position;
            }
        }
        nodes = rest;
    }
}
