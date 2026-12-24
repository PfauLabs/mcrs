use crate::follower::{STUCK_TICKS, stuck_reach};
use crate::{ControlInput, Follower, FollowerStep, PathAcceptance, PathEnd, PathResult, mob_speed};
use glam::DVec3;
use mcrs_minecraft_mob_view::{PathFailure, PathOrder, PathTarget, Progress};
use mcrs_minecraft_path::{Path, PathStatus};
use mcrs_voxel::BlockPos;

const RECOMPUTE_PAUSE: u64 = 20;
const COMPARE_PAUSE: u64 = 10;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    require(crate::MobControl)
)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Navigation {
    follower: Follower,
    held: Option<HeldOrder>,
    outcome: Progress,
    recomputed: u64,
    command: Option<Command>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Go(PathOrder),
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HeldOrder {
    order: PathOrder,
    searched: u64,
    request: Option<Request>,
    window: Option<Window>,
}

impl HeldOrder {
    fn due_request(&self, tick: u64) -> Option<Request> {
        self.request.filter(|request| request.since <= tick)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Window {
    start: DVec3,
    ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Request {
    since: u64,
    cause: Cause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    Order,
    BlockChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchRequest {
    pub target: BlockPos,
    pub since: u64,
}

impl Navigation {
    pub const fn go(&mut self, order: PathOrder) {
        self.command = Some(Command::Go(order));
    }

    pub const fn stop(&mut self) {
        self.command = Some(Command::Stop);
    }

    #[must_use]
    pub const fn order(&self) -> Option<&PathOrder> {
        match (&self.command, &self.held) {
            (Some(Command::Go(order)), _) => Some(order),
            (None, Some(held)) => Some(&held.order),
            _ => None,
        }
    }

    #[must_use]
    pub const fn progress(&self) -> Progress {
        match (self.order(), &self.command) {
            (Some(_), _) => Progress::Running,
            (None, Some(_)) => Progress::Idle,
            (None, None) => self.outcome,
        }
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        let stops = matches!(self.command, Some(Command::Stop));
        self.follower.path().filter(|_| !stops)
    }

    pub fn begin_tick(&mut self, position: DVec3, changed: &[BlockPos], tick: u64) {
        match self.command.take() {
            Some(Command::Go(order)) => self.hold(order, tick),
            Some(Command::Stop) => self.end(Progress::Idle),
            None => {}
        }
        self.notice_changes(position, changed, tick);
    }

    fn hold(&mut self, order: PathOrder, tick: u64) {
        let mut since = tick;
        if let Some(held) = &mut self.held {
            let same = held.order.target == order.target
                && held.order.reach == order.reach
                && held.order.length == order.length;
            if same {
                held.order.speed_modifier = order.speed_modifier;
                self.follower.set_speed_modifier(order.speed_modifier);
                return;
            }
            since = held.due_request(tick).map_or(tick, |waiting| waiting.since);
        }
        self.held = Some(HeldOrder {
            order,
            searched: tick,
            request: Some(Request {
                since,
                cause: Cause::Order,
            }),
            window: None,
        });
    }

    pub fn notice_position(&mut self, position: DVec3, width: f32, tick: u64) {
        let Some(held) = &mut self.held else {
            return;
        };
        if self.follower.is_off_path(position, width) {
            self.follower.drop_path();
            held.request = Some(Request {
                since: held.due_request(tick).map_or(tick, |waiting| waiting.since),
                cause: Cause::Order,
            });
        }
    }

    fn notice_changes(&mut self, position: DVec3, changed: &[BlockPos], tick: u64) {
        let Some(held) = self.held.as_mut().filter(|held| held.request.is_none()) else {
            return;
        };
        let Some(path) = self.follower.path() else {
            return;
        };
        let Some(end) = path.nodes.last() else {
            return;
        };
        let middle = (position + end.position.as_dvec3()) / 2.0;
        let left = path.nodes.len().saturating_sub(path.next) as f64;
        let near = |at: &BlockPos| {
            let centre = at.as_dvec3() + DVec3::splat(0.5);
            centre.distance_squared(middle) < left * left
        };
        if changed.iter().any(near) {
            held.request = Some(Request {
                since: tick.max(self.recomputed.saturating_add(RECOMPUTE_PAUSE + 1)),
                cause: Cause::BlockChange,
            });
        }
    }

    #[must_use]
    pub fn target_to_compare(&self, tick: u64) -> Option<PathTarget> {
        let held = self.held.as_ref()?;
        let due = held.due_request(tick).is_some()
            || matches!(held.order.target, PathTarget::Entity(_))
                && (!self.follower.is_running()
                    || tick.saturating_sub(held.searched) >= COMPARE_PAUSE);
        due.then_some(held.order.target)
    }

    pub fn compare(
        &mut self,
        target: Result<BlockPos, PathFailure>,
        tick: u64,
    ) -> Option<SearchRequest> {
        let held = self.held.as_mut()?;
        let reach = held.order.reach;
        let target = match target {
            Ok(target) => target,
            Err(failure) => {
                self.end(Progress::Unreachable(failure));
                return None;
            }
        };
        let reuses = |path: &Path| {
            path.status == PathStatus::Reached && path.target == target && path.reach <= reach
        };
        let since = match held.due_request(tick) {
            Some(request)
                if request.cause == Cause::Order && self.follower.path().is_some_and(reuses) =>
            {
                held.request = None;
                held.searched = tick;
                self.follower.set_speed_modifier(held.order.speed_modifier);
                return None;
            }
            Some(request) => request.since,
            None if self.follower.leads_to(target, reach) => {
                if !self.follower.is_running() {
                    self.end_at_goal();
                }
                return None;
            }
            None if self.follower.status() != PathStatus::Reached
                && tick.saturating_sub(held.searched) < COMPARE_PAUSE =>
            {
                return None;
            }
            None => {
                held.request = Some(Request {
                    since: tick,
                    cause: Cause::Order,
                });
                tick
            }
        };
        Some(SearchRequest { target, since })
    }

    pub fn accept(
        &mut self,
        found: Option<&mut Path>,
        input: &ControlInput,
        is_cauldron: impl Fn(BlockPos) -> bool,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
    ) {
        let Some(held) = &mut self.held else {
            return;
        };
        let cause = held.request.take().map(|request| request.cause);
        held.searched = input.tick;
        if cause == Some(Cause::BlockChange) {
            self.recomputed = input.tick;
        }
        let keeps_path = cause == Some(Cause::Order)
            && matches!(held.order.target, PathTarget::Entity(_))
            && self.follower.is_running();
        let result = match found {
            Some(path) => PathResult::Search(path),
            None if keeps_path => PathResult::NoPathToEntity,
            None => PathResult::NoPath,
        };
        let acceptance = self.follower.accept(
            result,
            held.order.speed_modifier,
            input,
            is_cauldron,
            has_floatable_fluid,
        );
        if acceptance == PathAcceptance::Dropped {
            self.end(Progress::Unreachable(PathFailure::NoWay));
        }
    }

    pub fn step(
        &mut self,
        input: &ControlInput,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
        floor_level: impl Fn(BlockPos) -> Option<f64>,
    ) -> FollowerStep {
        let followed = self.follower.step(input, has_floatable_fluid, floor_level);
        let Some(held) = &mut self.held else {
            return followed;
        };
        let replaced = held
            .request
            .is_some_and(|request| request.cause == Cause::Order);
        match followed.ended {
            Some(PathEnd::Done) if !replaced => {
                held.request = None;
                if matches!(held.order.target, PathTarget::Block(_)) {
                    self.end_at_goal();
                }
            }
            Some(PathEnd::Stuck | PathEnd::TimedOut) if !replaced => self.end(Progress::Stuck),
            _ => {}
        }
        if self.makes_no_progress(input) {
            self.end(Progress::Stuck);
            return FollowerStep {
                wanted: None,
                ended: Some(PathEnd::Stuck),
            };
        }
        followed
    }

    fn makes_no_progress(&mut self, input: &ControlInput) -> bool {
        let Some(held) = &mut self.held else {
            return false;
        };
        let reach = stuck_reach(mob_speed(held.order.speed_modifier, input.movement_speed));
        let waits = held.due_request(input.tick).is_some();
        let window = held.window.get_or_insert(Window {
            start: input.position,
            ticks: 0,
        });
        let moved = (input.position - window.start).with_y(0.0).length_squared();
        if moved >= reach * reach {
            *window = Window {
                start: input.position,
                ticks: 0,
            };
        } else if !waits {
            window.ticks = window.ticks.saturating_add(1);
        }
        window.ticks > STUCK_TICKS
    }

    fn end_at_goal(&mut self) {
        self.end(match self.follower.status() {
            PathStatus::Reached => Progress::Arrived,
            PathStatus::NoWay => Progress::Unreachable(PathFailure::NoWay),
            PathStatus::SearchLimit => Progress::Unreachable(PathFailure::SearchLimit),
        });
    }

    fn end(&mut self, outcome: Progress) {
        self.follower.drop_path();
        self.held = None;
        self.outcome = outcome;
    }
}
