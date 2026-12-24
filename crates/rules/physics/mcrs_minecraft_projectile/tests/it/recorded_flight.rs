use glam::DVec3;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_projectile::{Flight, Medium, turned};

const RECORDED: &str = include_str!("../fixtures/recorded_flight.txt");

fn vector(words: &[&str]) -> DVec3 {
    let [x, y, z] = [0, 1, 2].map(|axis| words[axis].parse().unwrap());
    DVec3::new(x, y, z)
}

#[test]
fn prj_flt_001_002_and_006_the_flight_equals_the_recorded_ticks() {
    let mut flight = Flight::ARROW;
    let mut medium = Medium::Air;
    let mut next_medium = Medium::Air;
    let mut position = DVec3::ZERO;
    let mut velocity = DVec3::ZERO;
    let mut orientation = OrientationState::default();
    let mut ticks = 0;
    for line in RECORDED.lines().filter(|line| !line.starts_with('#')) {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let ["launch", kind, place, start @ ..] = words.as_slice() {
            flight = match *kind {
                "arrow" => Flight::ARROW,
                _ => Flight::THROWN,
            };
            medium = Medium::Air;
            next_medium = match *place {
                "water" => Medium::Water,
                _ => Medium::Air,
            };
            position = vector(&start[..3]);
            velocity = vector(&start[3..]);
            orientation = OrientationState::default();
            continue;
        }
        let step = flight.step(velocity, medium);
        position += step.displacement;
        velocity = step.after;
        orientation = turned(&orientation, step.at_hit);
        medium = next_medium;
        ticks += 1;
        assert!(
            position.abs_diff_eq(vector(&words[..3]), 1.0E-12),
            "{line}: {position}"
        );
        assert!(
            velocity.abs_diff_eq(vector(&words[3..6]), 1.0E-12),
            "{line}: {velocity}"
        );
        let [yaw, pitch] = [6, 7].map(|word| words[word].parse::<f32>().unwrap());
        assert!(
            (orientation.yaw - yaw).abs() < 1.0E-3,
            "{line}: {orientation:?}"
        );
        assert!(
            (orientation.pitch - pitch).abs() < 1.0E-3,
            "{line}: {orientation:?}"
        );
    }
    assert_eq!(ticks, 14);
}
