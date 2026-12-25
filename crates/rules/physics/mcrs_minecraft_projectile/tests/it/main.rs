#![cfg(test)]

mod recorded_flight;

use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_projectile::{
    Flight, FlightStep, Medium, ProjectileFamily, body_hit, facing, hit_margin, turned,
};

fn close(left: DVec3, right: DVec3) -> bool {
    left.abs_diff_eq(right, 1.0E-6)
}

#[test]
fn prj_flt_001_and_002_the_order_of_the_move_and_the_forces() {
    let start = DVec3::new(2.0, 1.0, 0.0);
    let thrown = |velocity| FlightStep {
        displacement: velocity,
        at_hit: velocity,
        after: velocity,
    };
    for (name, flight, medium, expected) in [
        (
            "an arrow in air",
            Flight::ARROW,
            Medium::Air,
            FlightStep {
                displacement: start,
                at_hit: start,
                after: DVec3::new(1.98, 0.94, 0.0),
            },
        ),
        (
            "an arrow in water",
            Flight::ARROW,
            Medium::Water,
            FlightStep {
                displacement: start,
                at_hit: DVec3::new(1.2, 0.6, 0.0),
                after: DVec3::new(1.2, 0.55, 0.0),
            },
        ),
        (
            "a snowball in air",
            Flight::THROWN,
            Medium::Air,
            thrown(DVec3::new(1.98, 0.9603, 0.0)),
        ),
        (
            "a snowball in water",
            Flight::THROWN,
            Medium::Water,
            thrown(DVec3::new(1.6, 0.776, 0.0)),
        ),
    ] {
        let step = flight.step(start, medium);
        assert!(
            close(step.displacement, expected.displacement)
                && close(step.at_hit, expected.at_hit)
                && close(step.after, expected.after),
            "{name}: {step:?}"
        );
    }
}

#[test]
fn prj_lib_005_a_step_is_not_longer_than_the_limit() {
    let step = Flight::ARROW.step(DVec3::X * 1.0E9, Medium::Air);
    assert_eq!(step.displacement, DVec3::X * Flight::MAX_SPEED);
    let falling = Flight {
        air_drag: 1.0,
        ..Flight::THROWN
    };
    let step = falling.step(DVec3::NEG_Y * Flight::MAX_SPEED, Medium::Air);
    assert_eq!(step.displacement, DVec3::NEG_Y * Flight::MAX_SPEED);
    for flight in [Flight::ARROW, Flight::THROWN] {
        let flight = Flight {
            gravity: Flight::MAX_SPEED,
            air_drag: f32::MAX,
            water_drag: f32::MIN,
            ..flight
        };
        for medium in [Medium::Air, Medium::Water] {
            let step = flight.step(DVec3::new(10.0, 0.0, 10.0), medium);
            for velocity in [step.displacement, step.at_hit, step.after] {
                let longest = Flight::MAX_SPEED * (1.0 + f64::EPSILON * 4.0);
                assert!(velocity.length() <= longest, "{medium:?}: {step:?}");
            }
        }
    }
}

#[test]
fn prj_flt_006_the_rotation_follows_the_velocity_by_a_fifth_of_the_turn() {
    assert_eq!(facing(DVec3::Z), OrientationState::facing(0.0, 0.0));
    let up = facing(DVec3::new(1.0, 1.0, 0.0));
    assert!((up.yaw - 90.0).abs() < 1.0E-3 && (up.pitch - 45.0).abs() < 1.0E-3);
    assert_eq!(
        up.head_yaw, 0.0,
        "TRK-UPD-008: only a living entity has one"
    );
    let old = OrientationState::facing(170.0, 0.0);
    let target = DVec3::new(
        -(10.0_f64.to_radians().sin()),
        0.0,
        -(10.0_f64.to_radians().cos()),
    );
    let next = turned(&old, target);
    assert!(
        (next.yaw - 174.0).abs() < 1.0E-2,
        "across 180 degrees: {next:?}"
    );
    let still = turned(&old, DVec3::ZERO);
    assert!(
        (still.yaw - 136.0).abs() < 1.0E-2,
        "the target of no motion is 0: {still:?}"
    );
}

#[test]
fn prj_tst_002_the_margin_grows_with_the_age() {
    for (age, margin) in [
        (0, 0.0),
        (2, 0.0),
        (3, 0.05),
        (5, 0.15),
        (8, 0.3),
        (200, 0.3),
    ] {
        assert!((hit_margin(age) - margin).abs() < 1.0E-6, "age {age}");
    }
}

#[test]
fn prj_tst_002_the_three_ways_to_hit_a_box() {
    use ProjectileFamily::{Arrow, Thrown};
    let bounds = Aabb::new(DVec3::new(2.0, 0.0, -0.5), DVec3::new(3.0, 2.0, 0.5));
    let along = DVec3::X * 10.0;
    let graze = DVec3::new(0.0, 1.0, 0.7);
    let centre = DVec3::Y;
    let inside = DVec3::new(2.5, 1.0, 0.0);
    for (name, family, from, clear, expected) in [
        (
            "an arrow at the exact box",
            Arrow,
            centre,
            true,
            Some(DVec3::new(2.0, 1.0, 0.0)),
        ),
        (
            "a snowball at the larger box",
            Thrown,
            centre,
            true,
            Some(DVec3::new(1.7, 1.0, 0.0)),
        ),
        (
            "an arrow that grazes",
            Arrow,
            graze,
            true,
            Some(DVec3::new(1.7, 1.0, 0.7)),
        ),
        (
            "an arrow that grazes behind a wall",
            Arrow,
            graze,
            false,
            None,
        ),
        (
            "a snowball that grazes behind a wall",
            Thrown,
            graze,
            false,
            Some(DVec3::new(1.7, 1.0, 0.7)),
        ),
        (
            "an arrow that starts inside",
            Arrow,
            inside,
            true,
            Some(inside),
        ),
        (
            "an arrow that passes",
            Arrow,
            DVec3::new(0.0, 1.0, 0.9),
            true,
            None,
        ),
        (
            "an arrow that starts behind",
            Arrow,
            DVec3::new(4.0, 1.0, 0.0),
            true,
            None,
        ),
    ] {
        let hit = body_hit(family, from, along, &bounds, 0.3, |_, _| clear);
        let same = match (hit, expected) {
            (Some(hit), Some(expected)) => close(hit, expected),
            (None, None) => true,
            _ => false,
        };
        assert!(same, "{name}: {hit:?}");
    }
}
