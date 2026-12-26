use std::collections::BTreeMap;

use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use serde::Deserialize;

const RECORD: &str = include_str!(
    "../../../../../../tools/vanilla-server/experiments/land-mobs/record/land_mobs.json"
);
const STEPS_PER_DEGREE: f32 = 256.0 / 360.0;
const TICKS_PER_UPDATE: f32 = 3.0;

#[derive(Deserialize)]
struct Recorded {
    head_turn: (f32, u32, u32),
    pitch_up: (f32, u32, u32),
    pitch_down: (f32, u32, u32),
    head_yaw: (f32, u32, u32),
}

#[test]
fn trk_type_006_the_head_of_each_land_mob_stops_at_the_limits_of_the_recording() {
    let recorded: BTreeMap<String, Recorded> =
        serde_json::from_str(RECORD).expect("the recording is JSON");
    assert_eq!(recorded.len(), 12);
    for (name, seen) in recorded {
        let limits = EntityType::read(&name)
            .and_then(HeadLimits::of)
            .unwrap_or_else(|| panic!("{name} has head limits"));
        for (measure, steps, degrees) in [
            (
                "turn speed",
                seen.head_turn.0,
                limits.turn_speed * TICKS_PER_UPDATE,
            ),
            ("pitch up", seen.pitch_up.0, limits.pitch_limit),
            ("pitch down", seen.pitch_down.0, limits.pitch_limit),
            ("head yaw", seen.head_yaw.0, limits.head_yaw_limit),
        ] {
            let expected = degrees * STEPS_PER_DEGREE;
            assert!(
                (steps - expected).abs() < 1.0,
                "{name} {measure}: {steps} angle steps are not {expected}"
            );
        }
    }
}
