use super::fixture::PIG_LOOK;
use super::fixture::path;

use glam::DVec2;
use glam::DVec3;
use mcrs_minecraft_entity_tick::turn_body;
use mcrs_minecraft_mob_control::ControlInput;
use mcrs_minecraft_mob_control::ControlOutput;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_control::ShapeChanges;
use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_trig::wrap_degrees;
use mcrs_voxel::BlockPos;

struct Walker {
    control: MobControl,
    navigation: Navigation,
    walk: PathWalk,
    order: OrderId,
    input: ControlInput,
    gait: GaitState,
    moves: bool,
}

impl Walker {
    fn new(position: DVec3) -> Self {
        Self {
            control: MobControl::default(),
            navigation: Navigation::default(),
            walk: PathWalk::default(),
            order: OrderId::default(),
            input: super::fixture::input(position),
            gait: GaitState::default(),
            moves: true,
        }
    }

    fn walk_to(&mut self, target: BlockPos) {
        self.walk_at(target, 1.0);
    }

    fn walk_at(&mut self, target: BlockPos, speed_modifier: f32) {
        let tick = self.input.tick;
        let mut order = PathOrder::to(PathTarget::Block(target));
        order.speed_modifier = speed_modifier;
        self.order = self.navigation.go(order);
        self.walk.begin_tick(
            &mut self.navigation,
            self.input.position,
            &ShapeChanges::default(),
            tick,
        );
        if self
            .walk
            .compare(&mut self.navigation, Ok(target), tick)
            .is_some()
        {
            self.walk.accept(
                &mut self.navigation,
                Some(&mut path([target])),
                &self.input,
                |_| false,
                |_| false,
            );
        }
    }

    fn progress(&self) -> Progress {
        self.navigation.progress(self.order)
    }

    fn tick(&mut self) -> ControlOutput {
        let output = self.control.before_travel(
            &mut self.navigation,
            &mut self.walk,
            &self.input,
            &PIG_LOOK,
            |_| false,
            |_| None,
        );
        let input = &mut self.input;
        let mut rotations = input.rotations;
        rotations.yaw = output.yaw.unwrap_or(rotations.yaw);
        rotations.pitch = output.pitch.unwrap_or(rotations.pitch);
        rotations.head_yaw = output.head_yaw.unwrap_or(rotations.head_yaw);
        let (forward, speed) = output
            .steering
            .map_or((0.0, 0.0), |steering| (steering.forward, steering.speed));
        input.speed = speed;
        let step = if self.moves {
            f64::from(forward * speed) * 2.2026
        } else {
            0.0
        };
        let radians = f64::from(rotations.yaw).to_radians();
        let end = DVec3::new(
            input.position.x - radians.sin() * step,
            input.position.y,
            input.position.z + radians.cos() * step,
        );
        let moved = DVec2::new(end.x - input.position.x, end.z - input.position.z);
        let limit = input.shape.head_yaw_limit;
        turn_body(moved, limit, &mut rotations, &mut self.gait);
        input.rotations = rotations;
        input.position = end;
        input.tick += 1;
        output
    }
}

#[test]
fn fol_006_repeated_walks_keep_the_stuck_window_when_speed_changes() {
    let mut walker = Walker::new(DVec3::ZERO);
    walker.moves = false;
    walker.input.speed = 0.25;
    for tick in 1..=101 {
        walker.walk_at(BlockPos::new(10, 0, 0), if tick < 50 { 1.0 } else { 2.0 });
        let output = walker.tick();
        let expected = if tick == 101 {
            Progress::Stuck
        } else {
            Progress::Running
        };
        assert_eq!(walker.progress(), expected, "follower tick {tick}");
        if tick == 50 {
            assert_eq!(output.steering.unwrap().speed, 0.5);
        }
    }
}

#[test]
fn fol_004_repeated_walks_keep_the_timeout_for_the_current_node() {
    let mut walker = Walker::new(DVec3::ZERO);
    walker.moves = false;
    walker.input.speed = 0.25;
    let target = BlockPos::new(10, 0, 0);
    walker.walk_to(target);
    walker.tick();
    assert_eq!(walker.progress(), Progress::Running);
    walker.input.tick = 10_000;
    walker.walk_to(target);
    walker.tick();
    assert_eq!(walker.progress(), Progress::Stuck);
}

#[test]
fn req_004_a_changed_node_restarts_the_stuck_window() {
    for target in [
        BlockPos::new(20, 0, 0),
        BlockPos::new(10, 1, 0),
        BlockPos::new(10, 0, 10),
    ] {
        let mut walker = Walker::new(DVec3::ZERO);
        walker.moves = false;
        walker.input.speed = 0.25;
        walker.walk_to(BlockPos::new(10, 0, 0));
        for _ in 0..100 {
            walker.tick();
            assert_eq!(walker.progress(), Progress::Running);
        }
        walker.walk_to(target);
        for _ in 0..100 {
            walker.tick();
            assert_eq!(walker.progress(), Progress::Running, "target {target:?}");
        }
        walker.tick();
        assert_eq!(walker.progress(), Progress::Stuck);
    }
}

#[test]
fn fol_003_zero_speed_does_not_report_stuck() {
    let mut walker = Walker::new(DVec3::ZERO);
    walker.moves = false;
    walker.input.movement_speed = 0.0;
    for _ in 0..101 {
        walker.walk_to(BlockPos::new(10, 0, 0));
        walker.tick();
        assert_eq!(walker.progress(), Progress::Running);
    }
    assert!(
        walker.walk.path().is_some(),
        "zero speed must keep the route"
    );
}

#[test]
fn fol_003_reaching_the_node_precedes_the_stuck_check_at_tick_101() {
    let mut walker = Walker::new(DVec3::ZERO);
    walker.moves = false;
    let target = BlockPos::new(10, 0, 0);
    for _ in 0..100 {
        walker.walk_to(target);
        walker.tick();
        assert_eq!(walker.progress(), Progress::Running);
    }
    walker.input.position = target.bottom_centre();
    walker.walk_to(target);
    walker.tick();
    assert_eq!(walker.progress(), Progress::Arrived);
}

#[test]
fn a_walker_reaches_its_target_and_stops() {
    let mut walker = Walker::new(DVec3::new(0.5, 0.0, 0.5));
    walker.walk_to(BlockPos::new(8, 0, 3));
    assert_eq!(walker.progress(), Progress::Running);
    let distance = (8.0_f64 * 8.0 + 3.0 * 3.0).sqrt();
    let steady = 0.25 * 0.25 * 2.2026;
    let mut ended = None;
    for tick in 0..200 {
        walker.tick();
        if walker.progress() != Progress::Running {
            ended = Some(tick);
            break;
        }
    }
    let tick = ended.expect("the path ends");
    assert_eq!(walker.progress(), Progress::Arrived);
    assert!(
        f64::from(tick) <= (distance / steady).ceil() + 3.0,
        "the walker heads straight to the target at the stroll speed 0.1377; ended at {tick}"
    );
    let position = walker.input.position;
    assert!((position.x - 8.5).abs() < 0.45 && (position.z - 3.5).abs() < 0.45);
    assert_eq!(
        walker.tick().steering.unwrap().forward,
        0.0,
        "with no path the move control waits"
    );
}

#[test]
fn the_move_control_turns_the_yaw_by_at_most_ninety_degrees_in_a_tick() {
    let mut walker = Walker::new(DVec3::new(0.5, 0.0, 0.5));
    walker.moves = false;
    walker.walk_to(BlockPos::new(0, 0, -10));
    let first = walker.tick().yaw.unwrap();
    assert_eq!(
        wrap_degrees(first - 0.0).abs(),
        90.0,
        "the target is behind the mob"
    );
    let second = walker.tick().yaw.unwrap();
    assert!(
        wrap_degrees(second - 180.0).abs() < 1e-3,
        "the second tick faces the target: {second}"
    );
}

#[test]
fn the_head_follows_a_look_target_within_its_speed_and_limits() {
    let mut walker = Walker::new(DVec3::new(0.5, 0.0, 0.5));
    walker.moves = false;
    walker.control.look(&LookIntent::At {
        point: DVec3::new(-20.5, 30.0, 0.5),
        turn_speed: Some(10.0),
        pitch_limit: Some(40.0),
        hold: 12,
    });
    let mut previous = 0.0;
    for tick in 0..12 {
        let output = walker.tick();
        let head = output.head_yaw.unwrap();
        assert!(
            wrap_degrees(head - previous).abs() <= 10.0 + 1e-4,
            "tick {tick}"
        );
        assert_eq!(
            output.pitch,
            Some(-40.0),
            "the point is far above: the pitch is clamped"
        );
        previous = head;
    }
    assert!(
        wrap_degrees(previous - 90.0).abs() < 1e-3,
        "the yaw to -x is 90 degrees: {previous}"
    );
    let output = walker.tick();
    assert_eq!(
        output.pitch,
        Some(0.0),
        "with no hold the pitch is 0 at once"
    );
    assert!(
        (wrap_degrees(output.head_yaw.unwrap() - previous).abs() - 10.0).abs() < 1e-3,
        "with no hold the head returns to the body at 10 degrees in a tick"
    );
}

#[test]
fn a_standing_body_follows_a_still_head_after_ten_ticks() {
    let mut walker = Walker::new(DVec3::new(0.5, 0.0, 0.5));
    walker.moves = false;
    walker.input.rotations.head_yaw = 60.0;
    walker.control.look(&LookIntent::At {
        point: DVec3::new(
            -9.5,
            0.765,
            0.5 + 10.0 * (-30.0_f64).to_radians().tan().abs(),
        ),
        turn_speed: Some(10.0),
        pitch_limit: Some(40.0),
        hold: 200,
    });
    let mut bodies = Vec::new();
    for _ in 0..40 {
        walker.tick();
        bodies.push(walker.input.rotations.body_yaw);
    }
    let head = walker.input.rotations.head_yaw;
    assert!(bodies.iter().take(10).all(|body| *body == bodies[0]));
    assert!(
        wrap_degrees(head - bodies[39]).abs() < 1e-3,
        "the body faces the head within 20 ticks of a still head: {head} against {}",
        bodies[39]
    );
}

#[test]
fn a_walker_that_does_not_move_drops_its_path_after_the_stuck_check() {
    let mut walker = Walker::new(DVec3::new(0.5, 0.0, 0.5));
    walker.moves = false;
    walker.walk_to(BlockPos::new(10, 0, 0));
    let ended = (1..=200).find_map(|tick| {
        walker.tick();
        Some((tick, walker.progress())).filter(|(_, progress)| *progress != Progress::Running)
    });
    assert_eq!(
        ended,
        Some((101, Progress::Stuck)),
        "the check fires after 101 ticks"
    );
}

#[test]
fn a_walking_head_stays_within_the_head_yaw_limit_of_the_body() {
    let mut walker = Walker::new(DVec3::new(0.5, 0.0, 0.5));
    walker.walk_to(BlockPos::new(0, 0, 20));
    walker.control.look(&LookIntent::At {
        point: DVec3::new(0.5, 0.765, -30.5),
        turn_speed: Some(10.0),
        pitch_limit: Some(40.0),
        hold: 100,
    });
    let mut widest: f32 = 0.0;
    for _ in 0..60 {
        let output = walker.tick();
        let body = walker.input.rotations.body_yaw;
        widest = widest.max(wrap_degrees(output.head_yaw.unwrap() - body).abs());
    }
    assert!(
        (widest - 75.0).abs() < 1e-3,
        "the head turns to the target behind as far as the limit allows: {widest}"
    );
}
