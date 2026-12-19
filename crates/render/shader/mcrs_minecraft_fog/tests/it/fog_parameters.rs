use mcrs_minecraft_fog::{
    CameraMedium, CameraSubject, FogInputs, FogParameters, FogRamp, RainFog, UnderwaterVision,
    fog_value, ramp,
};

const COLOR_TOLERANCE: f32 = 2.5e-5;
const DISTANCE_TOLERANCE: f32 = 1e-4;
const TWELVE_CHUNKS: FogRamp = FogRamp {
    start: 172.8,
    end: 192.0,
};

fn parity_scene(render_distance: u8) -> FogInputs {
    FogInputs {
        fog_color: [0.752941, 0.847059, 1.0],
        sky_color: [0.470588, 0.654902, 1.0],
        fog_end_distance: 1024.0,
        sky_fog_end_distance: 512.0,
        cloud_fog_end_distance: 2048.0,
        render_distance,
        cloud_distance: 128,
        camera_y: 80.0,
        min_y: -64.0,
        ..FogInputs::default()
    }
}

fn to_bytes(color: [f32; 3]) -> [u8; 3] {
    color.map(|c| (c * 255.0).round() as u8)
}

fn assert_near(case: &str, quantity: &str, actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{case}, {quantity}: got {actual}, the specification states {expected}"
    );
}

fn assert_ramp(case: &str, actual: FogRamp, expected: FogRamp) {
    assert_near(
        case,
        "start",
        actual.start,
        expected.start,
        DISTANCE_TOLERANCE,
    );
    assert_near(case, "end", actual.end, expected.end, DISTANCE_TOLERANCE);
}

#[test]
fn parity_tests_give_the_fog_parameters() {
    let cases = [
        (
            "CFOG-TEST-001",
            parity_scene(12),
            [0.711644, 0.818954, 1.0],
            FogRamp::NONE,
            TWELVE_CHUNKS,
            192.0,
        ),
        (
            "CFOG-TEST-002",
            parity_scene(5),
            [176.05 / 255.0, 205.14 / 255.0, 1.0],
            FogRamp::NONE,
            FogRamp {
                start: 72.0,
                end: 80.0,
            },
            80.0,
        ),
        (
            "CFOG-TEST-003",
            FogInputs {
                fog_color: [0.044291, 0.049827, 0.086275],
                sky_color: [0.0; 3],
                ..parity_scene(12)
            },
            [0.037813, 0.042539, 0.073656],
            FogRamp::NONE,
            TWELVE_CHUNKS,
            192.0,
        ),
        (
            "CFOG-TEST-004",
            FogInputs {
                fog_color: [0.374994, 0.421869, 0.6],
                sky_color: [0.404553, 0.450631, 0.536906],
                rain_level: 1.0,
                rain_fog_factor: 1.0,
                ..parity_scene(12)
            },
            [0.349732, 0.393120, 0.559360],
            FogRamp {
                start: -160.0,
                end: 768.0,
            },
            TWELVE_CHUNKS,
            192.0,
        ),
    ];
    for (name, inputs, color, env, render, sky_end) in cases {
        let fog = FogParameters::from_inputs(&inputs);
        for (actual, expected) in fog.color.into_iter().zip(color) {
            assert_near(name, "C", actual, expected, COLOR_TOLERANCE);
        }
        assert_ramp(name, fog.environmental, env);
        assert_ramp(name, fog.render_distance, render);
        assert_near(name, "se", fog.sky_end, sky_end, DISTANCE_TOLERANCE);
        assert_near(name, "ce", fog.cloud_end, 2048.0, DISTANCE_TOLERANCE);
    }
}

#[test]
fn environmental_fog_limits_and_rain_floor() {
    let cases = [
        (
            "dense fog",
            FogInputs {
                fog_start_distance: 10.0,
                fog_end_distance: 96.0,
                ..parity_scene(12)
            },
            FogRamp {
                start: 10.0,
                end: 96.0,
            },
        ),
        (
            "CFOG-ENV-001 nether floor",
            FogInputs {
                fog_start_distance: 10.0,
                fog_end_distance: 96.0,
                rain_fog_factor: 1.0,
                ..parity_scene(12)
            },
            FogRamp {
                start: -150.0,
                end: 96.0,
            },
        ),
        (
            "fog end at 512 blocks",
            FogInputs {
                fog_end_distance: 512.0,
                ..parity_scene(12)
            },
            FogRamp {
                start: 0.0,
                end: 512.0,
            },
        ),
        (
            "CFOG-ENV-001 end below 96",
            FogInputs {
                fog_start_distance: 0.0,
                fog_end_distance: 64.0,
                rain_fog_factor: 1.0,
                ..parity_scene(12)
            },
            FogRamp {
                start: -160.0,
                end: 64.0,
            },
        ),
        (
            "fog end above 512 blocks",
            FogInputs {
                fog_end_distance: 512.1,
                ..parity_scene(12)
            },
            FogRamp::NONE,
        ),
    ];
    for (name, inputs, env) in cases {
        let fog = FogParameters::from_inputs(&inputs);
        assert_ramp(name, fog.environmental, env);
        assert_ramp(name, fog.render_distance, TWELVE_CHUNKS);
        assert_near(name, "se", fog.sky_end, 192.0, DISTANCE_TOLERANCE);
        assert_near(name, "ce", fog.cloud_end, 2048.0, DISTANCE_TOLERANCE);
    }
    let tiny = FogParameters::from_inputs(&FogInputs {
        rain_level: 1e-4,
        rain_fog_factor: 1e-4,
        ..parity_scene(12)
    });
    assert_eq!(
        ramp(512.0, tiny.environmental.start, tiny.environmental.end),
        0.0
    );
}

#[test]
fn rain_fog_values_match_parity_test_four() {
    let rain = FogParameters::from_inputs(&FogInputs {
        rain_level: 1.0,
        rain_fog_factor: 1.0,
        ..parity_scene(12)
    });
    for ((dx, dy, dz), expected) in [
        ((0.0_f32, 0.0_f32, 10.0_f32), 0.183190),
        ((100.0, -20.0, 50.0), 0.294804),
        ((180.0, 0.0, 0.0), 0.375),
    ] {
        let ds = (dx * dx + dy * dy + dz * dz).sqrt();
        let dc = (dx * dx + dz * dz).sqrt().max(dy.abs());
        assert_near(
            "CFOG-TEST-004",
            "v",
            fog_value(ds, dc, rain.environmental, rain.render_distance),
            expected,
            DISTANCE_TOLERANCE,
        );
    }
}

#[test]
fn sunrise_color_shows_toward_the_sun_from_four_chunks() {
    let share = 0.25 * (1.0 - 0.23429644);
    for (name, sun_angle, view_east, r, gray) in [
        ("sunset west r=4", 90.0, -0.5, 4, share),
        ("sunset east r=4", 90.0, 0.5, 4, 0.0),
        ("sunrise east r=4", 270.0, 0.5, 4, share),
        ("sunset west r=3", 90.0, -0.5, 3, 0.0),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            fog_color: [0.0; 3],
            sky_color: [0.0; 3],
            sunrise_color: [1.0; 3],
            sunrise_alpha: 0.5,
            sun_angle,
            view_east,
            ..parity_scene(r)
        });
        for c in fog.color {
            assert_near(name, "C", c, gray, COLOR_TOLERANCE);
        }
    }
}

#[test]
fn rain_fog_factor_and_void_darkness_match_spec() {
    let mut single = RainFog::new();
    assert_near(
        "CFOG-ENV-002 single tick",
        "q",
        single.step(1.0, 15, true, 1.0),
        0.2,
        DISTANCE_TOLERANCE,
    );
    let mut mid_light = RainFog::new();
    assert_near(
        "CFOG-ENV-002 light 11",
        "q",
        mid_light.step(1.0, 11, true, 1.0),
        0.2 * (3.0 / 7.0),
        DISTANCE_TOLERANCE,
    );
    let mut rain = RainFog::new();
    assert_eq!(rain.step(1.0, 8, true, 1.0), 0.0);
    assert_near(
        "CFOG-ENV-002 dry",
        "q",
        rain.step(1.0, 15, false, 10.0),
        0.5,
        DISTANCE_TOLERANCE,
    );
    assert_near(
        "CFOG-ENV-002 clamp",
        "q",
        rain.step(0.0, 15, true, 10.0),
        0.0,
        DISTANCE_TOLERANCE,
    );
    for _ in 0..20 {
        rain.step(1.0, 15, true, 1.0);
    }
    assert!(rain.factor() > 0.98 && rain.factor() <= 1.0);
    for _ in 0..50 {
        rain.step(0.0, 15, true, 1.0);
    }
    assert_eq!(rain.factor(), 0.0);

    for (name, camera_y, flat, factor) in [
        ("CFOG-COL-002 -32", -32.0, false, 1.0),
        ("CFOG-COL-002 -50", -50.0, false, 0.19140625),
        ("CFOG-COL-002 -64", -64.0, false, 0.0),
        ("CFOG-COL-002 flat -63", -63.0, true, 1.0),
        ("CFOG-COL-002 flat -63.5", -63.5, true, 0.25),
        ("CFOG-COL-002 flat -64", -64.0, true, 0.0),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            fog_color: [1.0; 3],
            sky_color: [1.0; 3],
            camera_y,
            flat,
            ..parity_scene(12)
        });
        for channel in fog.color {
            assert_near(name, "C", channel, factor, COLOR_TOLERANCE);
        }
    }
}

#[test]
fn underwater_vision_and_water_fog_match_parity_tables() {
    let mut vision = UnderwaterVision::new();
    for _ in 0..100 {
        vision.tick(true, false);
    }
    assert_near(
        "CMFG-WATR-002 100",
        "w",
        vision.factor(true),
        0.6,
        DISTANCE_TOLERANCE,
    );
    assert_eq!(vision.factor(false), 0.0);
    for _ in 0..3 {
        vision.tick(false, false);
    }
    assert_eq!(vision.timer(), 70);
    assert_near(
        "CMFG-WATR-002 resume",
        "w",
        vision.factor(true),
        0.42,
        DISTANCE_TOLERANCE,
    );
    let mut spectator = UnderwaterVision::new();
    for _ in 0..65 {
        spectator.tick(true, true);
    }
    assert_eq!((spectator.timer(), spectator.factor(true)), (600, 1.0));

    for (tv, w, end, rgb, v0) in [
        (0, 0.0, 24.0, [5, 5, 51], 0.25),
        (40, 0.24, 24.0, [10, 10, 100], 0.25),
        (50, 0.30, 28.8, [11, 11, 112], 0.217391),
        (100, 0.60, 57.6, [17, 17, 173], 0.121951),
        (350, 0.80, 76.8, [21, 21, 214], 0.094340),
        (600, 1.00, 96.0, [25, 25, 255], 0.076923),
    ] {
        let got_w = UnderwaterVision::with_timer(tv).factor(true);
        assert_near("CMFG-TEST-001", "w", got_w, w, DISTANCE_TOLERANCE);
        let fog = FogParameters::from_inputs(&FogInputs {
            medium: CameraMedium::Water,
            underwater_vision: got_w,
            ..parity_scene(12)
        });
        assert_ramp(
            "CMFG-TEST-001",
            fog.environmental,
            FogRamp { start: -8.0, end },
        );
        assert_eq!(
            (fog.sky_end, fog.cloud_end, to_bytes(fog.color)),
            (fog.environmental.end, fog.environmental.end, rgb)
        );
        assert_near(
            "CMFG-TEST-001",
            "v0",
            ramp(0.0, fog.environmental.start, fog.environmental.end),
            v0,
            DISTANCE_TOLERANCE,
        );
    }

    for (tv, end, rgb) in [
        (0, 20.4, [35, 35, 23]),
        (100, 48.96, [167, 167, 110]),
        (600, 81.6, [255, 255, 168]),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            medium: CameraMedium::Water,
            water_fog_color: [0x23_u8, 0x23, 0x17].map(|b| f32::from(b) / 255.0),
            water_fog_end_distance: 81.6,
            underwater_vision: UnderwaterVision::with_timer(tv).factor(true),
            ..parity_scene(12)
        });
        assert_near(
            "CMFG-TEST-002",
            "ee",
            fog.environmental.end,
            end,
            DISTANCE_TOLERANCE,
        );
        assert_eq!(to_bytes(fog.color), rgb);
    }
}

#[test]
fn water_fog_void_darkness_other_entities_and_render_clamp() {
    for (camera_y, w, rgb) in [
        (-50.0, 0.0, [1, 1, 10]),
        (-50.0, 1.0, [25, 25, 255]),
        (-64.0, 0.0, [0, 0, 0]),
        (-64.0, 1.0, [0, 0, 0]),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            medium: CameraMedium::Water,
            camera_y,
            underwater_vision: w,
            ..parity_scene(12)
        });
        assert_eq!(to_bytes(fog.color), rgb, "CMFG-TEST-003");
    }

    let dev = FogParameters::from_inputs(&FogInputs {
        medium: CameraMedium::Water,
        water_fog_color: [0.0, 0x44 as f32 / 255.0, 0x88 as f32 / 255.0],
        underwater_vision: 1.0,
        ..parity_scene(12)
    });
    assert_eq!(to_bytes(dev.color), [0, 128, 255], "CMFG-DEV-001");

    let other = FogParameters::from_inputs(&FogInputs {
        medium: CameraMedium::Water,
        camera_subject: CameraSubject::OtherEntity,
        ..parity_scene(12)
    });
    assert_eq!(
        (to_bytes(other.color), other.environmental.end),
        ([25, 25, 255], 96.0)
    );

    let clamped = FogParameters::from_inputs(&FogInputs {
        medium: CameraMedium::Water,
        underwater_vision: 1.0,
        ..parity_scene(2)
    });
    assert_near(
        "CMFG-TEST-006",
        "v",
        fog_value(32.0, 32.0, clamped.environmental, clamped.render_distance),
        1.0,
        DISTANCE_TOLERANCE,
    );
}

#[test]
fn lava_and_powder_snow_ignore_void_darkness_and_match_modes() {
    for (name, medium, spectator, fire_resistance, rgb, start, end, ds, v) in [
        (
            "CMFG-TEST-004 normal",
            CameraMedium::Lava,
            false,
            false,
            [153, 25, 0],
            0.25,
            1.0,
            0.5,
            0.333333,
        ),
        (
            "CMFG-TEST-004 fire_res",
            CameraMedium::Lava,
            false,
            true,
            [153, 25, 0],
            0.0,
            5.0,
            2.5,
            0.5,
        ),
        (
            "CMFG-TEST-004 spectator",
            CameraMedium::Lava,
            true,
            true,
            [153, 25, 0],
            -8.0,
            96.0,
            44.0,
            0.5,
        ),
        (
            "CMFG-TEST-005 normal",
            CameraMedium::PowderSnow,
            false,
            false,
            [159, 187, 204],
            0.0,
            2.0,
            1.0,
            0.5,
        ),
        (
            "CMFG-TEST-005 fire_res",
            CameraMedium::PowderSnow,
            false,
            true,
            [159, 187, 204],
            0.0,
            2.0,
            1.0,
            0.5,
        ),
        (
            "CMFG-TEST-005 spectator",
            CameraMedium::PowderSnow,
            true,
            false,
            [159, 187, 204],
            -8.0,
            96.0,
            44.0,
            0.5,
        ),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            medium,
            spectator,
            fire_resistance,
            camera_y: -64.0,
            ..parity_scene(12)
        });
        assert_eq!(to_bytes(fog.color), rgb, "{name}");
        assert_ramp(name, fog.environmental, FogRamp { start, end });
        assert_eq!((fog.sky_end, fog.cloud_end), (end, end));
        assert_near(name, "v", ramp(ds, start, end), v, DISTANCE_TOLERANCE);
    }
}
