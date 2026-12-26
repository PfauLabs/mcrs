use crate::follower::{STUCK_TICKS, stuck_reach};
use crate::move_control::mob_speed;
use crate::navigation::{Command, HeldOrder};
use crate::{
    ControlInput, Follower, FollowerStep, Navigation, PathAcceptance, PathEnd, PathResult,
};
use glam::DVec3;
use mcrs_minecraft_mob_view::{PathFailure, PathTarget, Progress};
use mcrs_minecraft_path::{Path, PathStatus};
use mcrs_voxel::BlockPos;

const RECOMPUTE_PAUSE: u64 = 20;
const COMPARE_PAUSE: u64 = 10;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathWalk {
    follower: Follower,
    searched: u64,
    request: Option<Request>,
    window: Option<Window>,
    recomputed: u64,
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

impl PathWalk {
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.follower.path()
    }

    #[must_use]
    pub fn stuck_countdown(&self) -> u64 {
        self.follower.stuck_countdown()
    }

    fn due_request(&self, tick: u64) -> Option<Request> {
        self.request.filter(|request| request.since <= tick)
    }

    fn waiting_since(&self, tick: u64) -> u64 {
        self.due_request(tick).map_or(tick, |waiting| waiting.since)
    }

    pub fn begin_tick(
        &mut self,
        navigation: &mut Navigation,
        position: DVec3,
        changed: &[BlockPos],
        tick: u64,
    ) {
        if navigation.held().is_none() {
            self.reset();
        }
        match navigation.take_command() {
            Some(Command::Go(order)) => self.hold(navigation, order, tick),
            Some(Command::Stop) => {
                navigation.drop_held();
                self.reset();
            }
            None => {}
        }
        self.notice_changes(position, changed, tick);
    }

    fn hold(&mut self, navigation: &mut Navigation, order: HeldOrder, tick: u64) {
        let mut since = tick;
        if let Some(held) = navigation.held() {
            let same = held.target == order.order.target
                && held.reach == order.order.reach
                && held.length == order.order.length;
            if same {
                self.follower.set_speed_modifier(order.order.speed_modifier);
                navigation.hold(order);
                return;
            }
            since = self.waiting_since(tick);
        }
        navigation.hold(order);
        self.searched = tick;
        self.request = Some(Request {
            since,
            cause: Cause::Order,
        });
        self.window = None;
    }

    pub fn notice_position(
        &mut self,
        navigation: &Navigation,
        position: DVec3,
        width: f32,
        tick: u64,
    ) {
        if navigation.held().is_some() && self.follower.is_off_path(position, width) {
            self.follower.drop_path();
            self.request = Some(Request {
                since: self.waiting_since(tick),
                cause: Cause::Order,
            });
        }
    }

    fn notice_changes(&mut self, position: DVec3, changed: &[BlockPos], tick: u64) {
        if self.request.is_some() {
            return;
        }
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
            self.request = Some(Request {
                since: tick.max(self.recomputed.saturating_add(RECOMPUTE_PAUSE + 1)),
                cause: Cause::BlockChange,
            });
        }
    }

    #[must_use]
    pub fn target_to_compare(&self, navigation: &Navigation, tick: u64) -> Option<PathTarget> {
        let held = navigation.held()?;
        let due = self.due_request(tick).is_some()
            || matches!(held.target, PathTarget::Entity(_))
                && (!self.follower.is_running()
                    || tick.saturating_sub(self.searched) >= COMPARE_PAUSE);
        due.then_some(held.target)
    }

    pub fn compare(
        &mut self,
        navigation: &mut Navigation,
        target: Result<BlockPos, PathFailure>,
        tick: u64,
    ) -> Option<SearchRequest> {
        let held = *navigation.held()?;
        let reach = held.reach;
        let target = match target {
            Ok(target) => target,
            Err(failure) => {
                self.end(navigation, Progress::Unreachable(failure));
                return None;
            }
        };
        let reuses = |path: &Path| {
            path.status == PathStatus::Reached && path.target == target && path.reach <= reach
        };
        let since = match self.due_request(tick) {
            Some(request)
                if request.cause == Cause::Order && self.follower.path().is_some_and(reuses) =>
            {
                self.request = None;
                self.searched = tick;
                self.follower.set_speed_modifier(held.speed_modifier);
                return None;
            }
            Some(request) => request.since,
            None if self.follower.leads_to(target, reach) => {
                if !self.follower.is_running() {
                    self.end_at_goal(navigation);
                }
                return None;
            }
            None if self.follower.status() != PathStatus::Reached
                && tick.saturating_sub(self.searched) < COMPARE_PAUSE =>
            {
                return None;
            }
            None => {
                self.request = Some(Request {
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
        navigation: &mut Navigation,
        found: Option<&mut Path>,
        input: &ControlInput,
        is_cauldron: impl Fn(BlockPos) -> bool,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
    ) {
        let Some(&held) = navigation.held() else {
            return;
        };
        let cause = self.request.take().map(|request| request.cause);
        self.searched = input.tick;
        if cause == Some(Cause::BlockChange) {
            self.recomputed = input.tick;
        }
        let keeps_path = cause == Some(Cause::Order)
            && matches!(held.target, PathTarget::Entity(_))
            && self.follower.is_running();
        let result = match found {
            Some(path) => PathResult::Search(path),
            None if keeps_path => PathResult::NoPathToEntity,
            None => PathResult::NoPath,
        };
        let acceptance = self.follower.accept(
            result,
            held.speed_modifier,
            input,
            is_cauldron,
            has_floatable_fluid,
        );
        if acceptance == PathAcceptance::Dropped {
            self.end(navigation, Progress::Unreachable(PathFailure::NoWay));
        }
    }

    pub fn step(
        &mut self,
        navigation: &mut Navigation,
        input: &ControlInput,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
        floor_level: impl Fn(BlockPos) -> Option<f64>,
    ) -> FollowerStep {
        let followed = self.follower.step(input, has_floatable_fluid, floor_level);
        let Some(&held) = navigation.held() else {
            return followed;
        };
        let replaced = self
            .request
            .is_some_and(|request| request.cause == Cause::Order);
        match followed.ended {
            Some(PathEnd::Done) if !replaced => {
                self.request = None;
                if matches!(held.target, PathTarget::Block(_)) {
                    self.end_at_goal(navigation);
                }
            }
            Some(PathEnd::Stuck | PathEnd::TimedOut) if !replaced => {
                self.end(navigation, Progress::Stuck);
            }
            _ => {}
        }
        if self.makes_no_progress(navigation, input) {
            self.end(navigation, Progress::Stuck);
            return FollowerStep {
                wanted: None,
                ended: Some(PathEnd::Stuck),
            };
        }
        followed
    }

    fn makes_no_progress(&mut self, navigation: &Navigation, input: &ControlInput) -> bool {
        let Some(held) = navigation.held() else {
            return false;
        };
        let reach = stuck_reach(mob_speed(held.speed_modifier, input.movement_speed));
        let waits = self.due_request(input.tick).is_some();
        let window = self.window.get_or_insert(Window {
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

    fn end_at_goal(&mut self, navigation: &mut Navigation) {
        let outcome = match self.follower.status() {
            PathStatus::Reached => Progress::Arrived,
            PathStatus::NoWay => Progress::Unreachable(PathFailure::NoWay),
            PathStatus::SearchLimit => Progress::Unreachable(PathFailure::SearchLimit),
        };
        self.end(navigation, outcome);
    }

    fn end(&mut self, navigation: &mut Navigation, outcome: Progress) {
        self.reset();
        navigation.finish(outcome);
    }

    fn reset(&mut self) {
        self.follower.drop_path();
        self.request = None;
        self.window = None;
    }
}
