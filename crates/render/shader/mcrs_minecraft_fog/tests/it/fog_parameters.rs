use mcrs_minecraft_fog::{CameraMedium, DenseFog, FogInputs, FogParameters, FogRamp, SkyDraw};

const COLOR_TOLERANCE: f32 = 2.5e-5;
const DISTANCE_TOLERANCE: f32 = 1e-4;
const TWELVE_CHUNKS: FogRamp = FogRamp::new(172.8, 192.0);

fn parity_scene(render_distance: u8) -> FogInputs {
    FogInputs {
        fog_color: [0.752941, 0.847059, 1.0],
        sky_color: [0.470588, 0.654902, 1.0],
        fog_end_distance: 1024.0,
        sky_fog_end_distance: 512.0,
        cloud_fog_end_distance: 2048.0,
        render_distance,
        cloud_distance: 128,
        water_fog_color: [5.0 / 255.0, 5.0 / 255.0, 51.0 / 255.0],
        water_fog_start_distance: -8.0,
        water_fog_end_distance: 96.0,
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
    assert_near(case, "strength", actual.strength, expected.strength, 1e-7);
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
            FogRamp::new(72.0, 80.0),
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
            FogRamp::new(-160.0, 768.0),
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
            FogRamp::new(10.0, 96.0),
        ),
        (
            "CFOG-ENV-001 nether floor",
            FogInputs {
                fog_start_distance: 10.0,
                fog_end_distance: 96.0,
                rain_fog_factor: 1.0,
                ..parity_scene(12)
            },
            FogRamp::new(-150.0, 96.0),
        ),
        (
            "fog end at 512 blocks",
            FogInputs {
                fog_end_distance: 512.0,
                ..parity_scene(12)
            },
            FogRamp::new(0.0, 512.0),
        ),
        (
            "CFOG-ENV-001 end below 96",
            FogInputs {
                fog_start_distance: 0.0,
                fog_end_distance: 64.0,
                rain_fog_factor: 1.0,
                ..parity_scene(12)
            },
            FogRamp::new(-160.0, 64.0),
        ),
        (
            "CFOG-ENV-001 nether q=0.5",
            FogInputs {
                fog_start_distance: 10.0,
                fog_end_distance: 96.0,
                rain_fog_factor: 0.5,
                ..parity_scene(12)
            },
            FogRamp::new(-70.0, 96.0),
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
}

#[test]
fn rain_fog_factor_scales_the_environmental_fog() {
    let cases = [
        ("CFOG-DEV-003 q=0", 0.0, 12, FogRamp::NONE),
        ("non-finite q", f32::NAN, 12, FogRamp::NONE),
        ("negative q", -0.5, 12, FogRamp::NONE),
        ("q above 1", 2.0, 12, FogRamp::new(-160.0, 768.0)),
        (
            "CFOG-DEV-003 q=1e-4",
            1e-4,
            12,
            FogRamp {
                start: -0.016,
                end: 1023.9744,
                strength: 1e-4,
            },
        ),
        (
            "CFOG-ENV-002 desert q=0.5",
            0.5,
            96,
            FogRamp {
                start: -80.0,
                end: 896.0,
                strength: 0.5,
            },
        ),
    ];
    for (name, q, render_distance, env) in cases {
        let fog = FogParameters::from_inputs(&FogInputs {
            rain_level: 1.0,
            rain_fog_factor: q,
            ..parity_scene(render_distance)
        });
        assert_ramp(name, fog.environmental, env);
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
fn void_darkness_scales_the_air_fog_colour() {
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
fn water_fog_follows_the_underwater_vision_factor() {
    let water = |rgb: [u8; 3], end: f32, camera_y: f32| FogInputs {
        medium: CameraMedium::Water,
        water_fog_color: rgb.map(|b| f32::from(b) / 255.0),
        water_fog_end_distance: end,
        camera_y,
        ..parity_scene(12)
    };
    let plain = water([0x05, 0x05, 0x33], 96.0, 0.0);
    let swamp = water([0x23, 0x23, 0x17], 81.6, 0.0);
    let deep = water([0x05, 0x05, 0x33], 96.0, -50.0);
    let floor = water([0x05, 0x05, 0x33], 96.0, -64.0);
    let blue = water([0x00, 0x44, 0x88], 96.0, 0.0);
    for (name, inputs, w, end, rgb) in [
        ("CMFG-TEST-001 tv=0", plain, 0.0, 24.0, [5, 5, 51]),
        ("CMFG-TEST-001 tv=40", plain, 0.24, 24.0, [10, 10, 100]),
        ("CMFG-TEST-001 tv=50", plain, 0.3, 28.8, [11, 11, 112]),
        ("CMFG-TEST-001 tv=100", plain, 0.6, 57.6, [17, 17, 173]),
        ("CMFG-TEST-001 tv=350", plain, 0.8, 76.8, [21, 21, 214]),
        ("CMFG-TEST-001 tv=600", plain, 1.0, 96.0, [25, 25, 255]),
        ("CMFG-TEST-002 tv=0", swamp, 0.0, 20.4, [35, 35, 23]),
        ("CMFG-TEST-002 tv=100", swamp, 0.6, 48.96, [167, 167, 110]),
        ("CMFG-TEST-002 tv=600", swamp, 1.0, 81.6, [255, 255, 168]),
        ("CMFG-TEST-003 y=-50 tv=0", deep, 0.0, 24.0, [1, 1, 10]),
        ("CMFG-TEST-003 y=-50 tv=600", deep, 1.0, 96.0, [25, 25, 255]),
        ("CMFG-TEST-003 y=-64 tv=0", floor, 0.0, 24.0, [0, 0, 0]),
        ("CMFG-TEST-003 y=-64 tv=600", floor, 1.0, 96.0, [0, 0, 0]),
        ("CMFG-DEV-001 zero channel", blue, 1.0, 96.0, [0, 128, 255]),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            underwater_vision: w,
            ..inputs
        });
        assert_ramp(name, fog.environmental, FogRamp::new(-8.0, end));
        assert_near(name, "se", fog.sky_end, end, DISTANCE_TOLERANCE);
        assert_near(name, "ce", fog.cloud_end, end, DISTANCE_TOLERANCE);
        assert_eq!(to_bytes(fog.color), rgb, "{name}");
    }
}

#[test]
fn water_fog_keeps_the_render_distance_ramp() {
    let fog = FogParameters::from_inputs(&FogInputs {
        medium: CameraMedium::Water,
        underwater_vision: 1.0,
        ..parity_scene(2)
    });
    assert_ramp(
        "CMFG-TEST-006 ee",
        fog.environmental,
        FogRamp::new(-8.0, 96.0),
    );
    assert_ramp(
        "CMFG-TEST-006 r=2",
        fog.render_distance,
        FogRamp::new(28.0, 32.0),
    );
}

#[test]
fn lava_and_powder_snow_ignore_void_darkness_and_match_modes() {
    for (name, medium, spectator, rgb, start, end) in [
        (
            "CMFG-TEST-004 survival",
            CameraMedium::Lava,
            false,
            [153, 25, 0],
            0.25,
            1.0,
        ),
        (
            "CMFG-TEST-004 spectator",
            CameraMedium::Lava,
            true,
            [153, 25, 0],
            -8.0,
            96.0,
        ),
        (
            "CMFG-TEST-005 survival",
            CameraMedium::PowderSnow,
            false,
            [159, 187, 204],
            0.0,
            2.0,
        ),
        (
            "CMFG-TEST-005 spectator",
            CameraMedium::PowderSnow,
            true,
            [159, 187, 204],
            -8.0,
            96.0,
        ),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            medium,
            spectator,
            camera_y: -64.0,
            ..parity_scene(12)
        });
        assert_eq!(to_bytes(fog.color), rgb, "{name}");
        assert_ramp(name, fog.environmental, FogRamp::new(start, end));
        assert_eq!((fog.sky_end, fog.cloud_end), (end, end), "{name}");
    }
}

fn assert_effect_fog(cases: &[(&str, FogInputs, f32, f32, f32, [f32; 3])]) {
    for &(name, inputs, es, ee, se, color) in cases {
        let fog = FogParameters::from_inputs(&inputs);
        let expected = if es == f32::MAX {
            FogRamp::NONE
        } else {
            FogRamp::new(es, ee)
        };
        assert_ramp(name, fog.environmental, expected);
        assert_near(name, "se", fog.sky_end, se, DISTANCE_TOLERANCE);
        assert_ramp(name, fog.render_distance, TWELVE_CHUNKS);
        for (actual, expected) in fog.color.into_iter().zip(color) {
            assert_near(name, "C", actual, expected, 1e-4);
        }
    }
}

#[test]
fn blindness_and_darkness_give_the_fog_parameters() {
    let white = FogInputs {
        fog_color: [1.0; 3],
        sky_color: [1.0; 3],
        ..parity_scene(12)
    };
    let blind = |ticks: Option<u32>, darkness: Option<f32>, camera_y: f32| FogInputs {
        blindness: Some(ticks.map_or(1.0, |ticks| (ticks as f32 / 20.0).min(1.0))),
        darkness,
        camera_y,
        ..white
    };
    let dark = |blend: f32| FogInputs {
        darkness: Some(blend),
        ..white
    };
    assert_effect_fog(&[
        (
            "CEFX-TEST-005 infinite",
            blind(None, None, 80.0),
            1.25,
            5.0,
            4.0,
            [0.0; 3],
        ),
        (
            "CEFX-TEST-005 d=20",
            blind(Some(20), None, 80.0),
            1.25,
            5.0,
            4.0,
            [0.0; 3],
        ),
        (
            "CEFX-TEST-005 d=19",
            blind(Some(19), None, 80.0),
            3.5875,
            14.35,
            11.48,
            [0.0025; 3],
        ),
        (
            "CEFX-TEST-005 d=10",
            blind(Some(10), None, 80.0),
            24.625,
            98.5,
            78.8,
            [0.25; 3],
        ),
        (
            "CEFX-TEST-005 d=0",
            blind(Some(0), None, 80.0),
            48.0,
            192.0,
            153.6,
            [1.0; 3],
        ),
        (
            "CEFX-TEST-005 d=10 y=-50",
            blind(Some(10), None, -50.0),
            24.625,
            98.5,
            78.8,
            [0.19140625; 3],
        ),
        ("CEFX-TEST-006 B=1", dark(1.0), 11.25, 15.0, 15.0, [0.0; 3]),
        (
            "CEFX-TEST-006 B=0.5",
            dark(0.5),
            77.625,
            103.5,
            103.5,
            [0.25; 3],
        ),
        (
            "CEFX-TEST-006 B=0",
            dark(0.0),
            144.0,
            192.0,
            192.0,
            [1.0; 3],
        ),
        (
            "CEFX-TEST-006 darkness and blindness d=10",
            blind(Some(10), Some(1.0), 80.0),
            24.625,
            98.5,
            78.8,
            [0.25; 3],
        ),
    ]);
}

#[test]
fn night_vision_and_fire_resistance_give_the_fog_parameters() {
    let noon = parity_scene(12);
    let midnight = FogInputs {
        fog_color: [0.044291, 0.049827, 0.086275],
        sky_color: [0.0; 3],
        ..noon
    };
    assert_effect_fog(&[
        (
            "CEFX-TEST-007 midnight N=1",
            FogInputs {
                night_vision: Some(1.0),
                ..midnight
            },
            f32::MAX,
            f32::MAX,
            192.0,
            [0.513373, 0.577536, 1.0],
        ),
        (
            "CEFX-TEST-007 midnight with darkness",
            FogInputs {
                night_vision: Some(1.0),
                darkness: Some(0.0),
                ..midnight
            },
            144.0,
            192.0,
            192.0,
            [0.037813, 0.042539, 0.073656],
        ),
        (
            "CEFX-TEST-007 powder snow N=1",
            FogInputs {
                medium: CameraMedium::PowderSnow,
                night_vision: Some(1.0),
                ..noon
            },
            0.0,
            2.0,
            2.0,
            [0.779412, 0.916667, 1.0],
        ),
        (
            "CEFX-TEST-007 lava N=1",
            FogInputs {
                medium: CameraMedium::Lava,
                night_vision: Some(1.0),
                blindness: Some(1.0),
                ..noon
            },
            0.25,
            1.0,
            1.0,
            [0.6, 25.0 / 255.0, 0.0],
        ),
        (
            "CEFX-TEST-007 water N=1",
            FogInputs {
                medium: CameraMedium::Water,
                night_vision: Some(1.0),
                ..noon
            },
            -8.0,
            24.0,
            24.0,
            [5.0 / 255.0, 5.0 / 255.0, 0.2],
        ),
        (
            "CMFG-LAVA-002 fire resistance",
            FogInputs {
                medium: CameraMedium::Lava,
                fire_resistance: true,
                ..noon
            },
            0.0,
            5.0,
            5.0,
            [0.6, 25.0 / 255.0, 0.0],
        ),
        (
            "CMFG-LAVA-002 spectator over fire resistance",
            FogInputs {
                medium: CameraMedium::Lava,
                fire_resistance: true,
                spectator: true,
                ..noon
            },
            -8.0,
            96.0,
            96.0,
            [0.6, 25.0 / 255.0, 0.0],
        ),
    ]);
}

#[test]
fn effect_colours_give_the_image_bytes() {
    let noon = parity_scene(12);
    let midnight = FogInputs {
        fog_color: [0.044291, 0.049827, 0.086275],
        sky_color: [0.0; 3],
        ..noon
    };
    for (name, inputs, bytes) in [
        (
            "CEFX-TEST-005 d=10 noon",
            FogInputs {
                blindness: Some(0.5),
                ..noon
            },
            [45, 52, 64],
        ),
        (
            "CEFX-TEST-005 d=10 y=-50",
            FogInputs {
                blindness: Some(0.5),
                camera_y: -50.0,
                ..noon
            },
            [35, 40, 49],
        ),
        (
            "CEFX-TEST-006 B=0.5 noon",
            FogInputs {
                darkness: Some(0.5),
                ..noon
            },
            [45, 52, 64],
        ),
        (
            "CEFX-TEST-007 midnight N=0.7",
            FogInputs {
                night_vision: Some(0.7),
                ..midnight
            },
            [95, 106, 184],
        ),
        (
            "CEFX-TEST-007 lava N=1",
            FogInputs {
                medium: CameraMedium::Lava,
                night_vision: Some(1.0),
                ..noon
            },
            [153, 25, 0],
        ),
        (
            "CEFX-TEST-007 blindness d=10 noon N=1",
            FogInputs {
                blindness: Some(0.5),
                night_vision: Some(1.0),
                ..noon
            },
            [181, 209, 255],
        ),
        (
            "CEFX-TEST-007 blindness d=20 N=1",
            FogInputs {
                blindness: Some(1.0),
                night_vision: Some(1.0),
                ..noon
            },
            [0, 0, 0],
        ),
    ] {
        let fog = FogParameters::from_inputs(&inputs);
        assert_eq!(to_bytes(fog.color), bytes, "{name}");
    }
}

#[test]
fn the_sky_hides_in_lava_powder_snow_blindness_and_darkness() {
    let air = parity_scene(12);
    for (name, inputs, sky) in [
        ("CMFG-PRIO-001 air", air, SkyDraw::Drawn),
        (
            "CMFG-PRIO-001 water",
            FogInputs {
                medium: CameraMedium::Water,
                ..air
            },
            SkyDraw::Drawn,
        ),
        (
            "CMFG-PRIO-001 night vision",
            FogInputs {
                night_vision: Some(1.0),
                ..air
            },
            SkyDraw::Drawn,
        ),
        (
            "CMFG-PRIO-001 lava",
            FogInputs {
                medium: CameraMedium::Lava,
                ..air
            },
            SkyDraw::Hidden,
        ),
        (
            "CMFG-PRIO-001 powder snow",
            FogInputs {
                medium: CameraMedium::PowderSnow,
                ..air
            },
            SkyDraw::Hidden,
        ),
        (
            "CEFX-TCK-001 blindness at d=0",
            FogInputs {
                blindness: Some(0.0),
                ..air
            },
            SkyDraw::Hidden,
        ),
        (
            "CMFG-PRIO-001 darkness at B=0",
            FogInputs {
                darkness: Some(0.0),
                ..air
            },
            SkyDraw::Hidden,
        ),
    ] {
        assert_eq!(FogParameters::from_inputs(&inputs).sky, sky, "{name}");
    }
}

#[test]
fn a_darkened_world_tints_the_fog_colour() {
    let fog = FogParameters::from_inputs(&FogInputs {
        medium: CameraMedium::Water,
        water_fog_color: [176.0, 205.0, 255.0].map(|channel| channel / 255.0),
        world_darkness: 1.0,
        ..FogInputs::default()
    });
    assert_eq!(to_bytes(fog.color), [123, 123, 153]);
}

#[test]
fn a_dense_fog_limits_the_distances_in_air() {
    for (name, start, end, expected) in [
        ("overworld", 0.0, 1024.0, FogRamp::new(0.0, 96.0)),
        (
            "farther than the limits",
            40.0,
            200.0,
            FogRamp::new(10.0, 96.0),
        ),
        ("nearer than the limits", 5.0, 50.0, FogRamp::new(5.0, 50.0)),
    ] {
        let fog = FogParameters::from_inputs(&FogInputs {
            fog_start_distance: start,
            fog_end_distance: end,
            cloud_fog_end_distance: 2048.0,
            cloud_distance: 128,
            dense_fog: DenseFog::On,
            ..parity_scene(12)
        });
        assert_ramp(name, fog.environmental, expected);
        assert_eq!(
            (fog.cloud_end, fog.sky),
            (expected.end, SkyDraw::Hidden),
            "{name}"
        );
    }
}
