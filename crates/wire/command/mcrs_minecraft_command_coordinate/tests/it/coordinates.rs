use crate::read;
use glam::{BVec3, DVec3, Vec2};
use mcrs_command_syntax::{LibraryError, Span, SuggestionBuilder, SuggestionList, SyntaxError};
use mcrs_minecraft_command_coordinate::{
    BlockPosArgument, Coordinates, CoordinatesError, PlaneCoordinates, RotationArgument,
    SwizzleArgument, Vec2Argument, Vec3Argument, WorldCoordinate, align, block_floor,
    rotation_toward,
};
use mcrs_minecraft_core::Look;

fn absolute(value: f64) -> WorldCoordinate {
    WorldCoordinate {
        value,
        relative: false,
    }
}

fn relative(value: f64) -> WorldCoordinate {
    WorldCoordinate {
        value,
        relative: true,
    }
}

#[test]
fn vec3_and_block_pos_read_world_and_local_coordinates() {
    let world = |x, y, z| Ok(Coordinates::World([x, y, z]));
    let local = |x, y, z| Ok(Coordinates::Local([x, y, z]));
    let argument = |error, at| Err(SyntaxError::argument(error, at));
    let library = |error, at| Err(SyntaxError::library(error, at));
    let mixed = |at| argument(CoordinatesError::PosMixed, at);
    let cases = [
        (
            "1 2 3",
            world(absolute(1.5), absolute(2.0), absolute(3.5)),
            world(absolute(1.0), absolute(2.0), absolute(3.0)),
        ),
        (
            "5.0 -0 -0",
            world(absolute(5.0), absolute(-0.0), absolute(0.5)),
            library(LibraryError::InvalidInt(Span::new(0, 3)), 0),
        ),
        (
            "-0 ~ ~",
            world(absolute(0.5), relative(0.0), relative(0.0)),
            world(absolute(0.0), relative(0.0), relative(0.0)),
        ),
        (
            "~ ~1 ~-2.5",
            world(relative(0.0), relative(1.0), relative(-2.5)),
            world(relative(0.0), relative(1.0), relative(-2.5)),
        ),
        ("^ ^ ^5", local(0.0, 0.0, 5.0), local(0.0, 0.0, 5.0)),
        ("~ ^ ~", mixed(2), mixed(2)),
        ("^ ~ ^", mixed(0), mixed(0)),
        (
            "1 2",
            argument(CoordinatesError::Pos3dIncomplete, 0),
            argument(CoordinatesError::Pos3dIncomplete, 0),
        ),
        (
            "1 2 ",
            argument(CoordinatesError::PosMissingDouble, 4),
            argument(CoordinatesError::PosMissingInt, 4),
        ),
        (
            "1  2 3",
            library(LibraryError::ExpectedDouble, 2),
            library(LibraryError::ExpectedInt, 2),
        ),
        (
            "~x ~ ~",
            library(LibraryError::ExpectedDouble, 1),
            library(LibraryError::ExpectedDouble, 1),
        ),
    ];
    for (input, vec3, block_pos) in cases {
        assert_eq!(read(&Vec3Argument::CENTERED, input).0, vec3, "vec3 {input}");
        assert_eq!(
            read(&BlockPosArgument, input).0,
            block_pos,
            "block_pos {input}"
        );
    }
}

#[test]
fn vec3_without_center_keeps_whole_numbers_exact() {
    let exact = Ok(Coordinates::World([
        absolute(1.0),
        absolute(2.0),
        absolute(3.0),
    ]));
    assert_eq!(read(&Vec3Argument::EXACT, "1 2 3").0, exact);
}

#[test]
fn vec3_completes_the_fields_that_the_input_lacks() {
    let cases: [(&str, &[&str]); 5] = [
        ("", &["~", "~ ~", "~ ~ ~"]),
        ("1 ", &["1 ~", "1 ~ ~"]),
        ("1 2", &["1 2 ~"]),
        ("^", &["^ ^", "^ ^ ^"]),
        ("1x", &[]),
    ];
    for (input, expected) in cases {
        let mut out = Vec::<mcrs_command_syntax::Suggestion<'_, ()>>::new();
        Vec3Argument::CENTERED.suggest(&mut SuggestionBuilder::new(input, 0, &mut out));
        let texts: Vec<String> = SuggestionList::build(input, &mut out)
            .iter()
            .map(|(text, _)| text.chars().collect())
            .collect();
        assert_eq!(texts, expected, "{input}");
    }
}

#[test]
fn local_coordinates_follow_the_rotation_of_the_source() {
    let origin = DVec3::new(0.5, 64.0, 0.5);
    let ahead = Look::default();
    let forwards = Coordinates::Local([0.0, 0.0, 1.0]).position(origin, origin, ahead);
    assert!(
        (forwards - DVec3::new(0.5, 64.0, 1.5)).abs().max_element() < 1e-6,
        "{forwards}"
    );
    let left = Coordinates::Local([1.0, 0.0, 0.0]).position(origin, origin, ahead);
    assert!(
        (left - DVec3::new(1.5, 64.0, 0.5)).abs().max_element() < 1e-6,
        "{left}"
    );
    let turned = Look {
        yaw: 90.0,
        pitch: 0.0,
    };
    let west = Coordinates::Local([0.0, 0.0, 2.0]).position(origin, origin, turned);
    assert!(
        (west - DVec3::new(-1.5, 64.0, 0.5)).abs().max_element() < 1e-6,
        "{west}"
    );
}

#[test]
fn rotation_needs_two_world_coordinates() {
    let cases = [
        ("~15 ~-5", None),
        (
            "90",
            Some(SyntaxError::argument(
                CoordinatesError::RotationIncomplete,
                0,
            )),
        ),
        (
            "^ ^",
            Some(SyntaxError::argument(CoordinatesError::PosMixed, 0)),
        ),
    ];
    for (input, error) in cases {
        assert_eq!(read(&RotationArgument, input).0.err(), error, "{input}");
    }
    let origin = Look {
        yaw: 30.0,
        pitch: 10.0,
    };
    let (value, _) = read(&RotationArgument, "~15 ~-5");
    assert_eq!(
        value.unwrap().resolve(origin),
        Look {
            yaw: 45.0,
            pitch: 5.0
        }
    );
}

#[test]
fn a_block_position_is_the_floor_of_the_point() {
    let origin = DVec3::new(10.7, 64.0, -0.3);
    let cases = [
        ("~ ~ ~", [10, 64, -1]),
        ("~0.5 ~-1 ~", [11, 63, -1]),
        ("5 -3 7", [5, -3, 7]),
        ("~3000000000 ~ ~", [i32::MAX, 64, -1]),
    ];
    for (input, expected) in cases {
        let coordinates = read(&BlockPosArgument, input).0.unwrap();
        assert_eq!(
            block_floor(coordinates.position(origin, origin, Look::default())),
            expected,
            "{input}"
        );
    }
}

#[test]
fn swizzle_reads_a_set_of_distinct_axes() {
    let axes = |x, y, z| Ok(BVec3::new(x, y, z));
    let invalid = |at| Err(SyntaxError::argument(CoordinatesError::SwizzleInvalid, at));
    let cases = [
        ("xz", axes(true, false, true), 2),
        ("zx", axes(true, false, true), 2),
        ("yzx", axes(true, true, true), 3),
        ("xz run", axes(true, false, true), 2),
        ("X", invalid(1), 1),
        ("xx", invalid(2), 2),
        ("xw", invalid(2), 2),
        ("x,z", invalid(2), 2),
        (" x", invalid(0), 0),
    ];
    for (input, expected, cursor) in cases {
        assert_eq!(read(&SwizzleArgument, input), (expected, cursor), "{input}");
    }
    let cases = [
        (
            BVec3::new(true, false, true),
            DVec3::new(1.7, 64.2, -0.2),
            DVec3::new(1.0, 64.2, -1.0),
        ),
        (
            BVec3::new(false, true, false),
            DVec3::new(1.7, 64.2, -0.2),
            DVec3::new(1.7, 64.0, -0.2),
        ),
        (
            BVec3::new(true, false, false),
            DVec3::new(3_000_000_000.5, 64.0, 0.0),
            DVec3::new(2_147_483_647.0, 64.0, 0.0),
        ),
    ];
    for (axes, from, to) in cases {
        assert_eq!(align(axes, from), to, "{axes:?}");
    }
}

#[test]
fn the_rotation_toward_a_point_uses_the_arctangent_of_the_game() {
    let from = DVec3::new(0.5, 64.0, 0.5);
    let cases = [
        (DVec3::new(10.5, 64.0, 0.5), (-90.0, -0.0)),
        (DVec3::new(0.5, 64.0, 10.5), (0.0, -0.0)),
        (DVec3::new(0.5, 74.0, 0.5), (-90.0, -90.0)),
        (from, (-90.0, -0.0)),
    ];
    for (to, expected) in cases {
        let Look { yaw, pitch } = rotation_toward(from, to);
        assert_eq!((yaw, pitch), expected, "{to}");
        assert_eq!(
            pitch.is_sign_negative(),
            expected.1.is_sign_negative(),
            "{to}"
        );
    }
    let down = rotation_toward(from + DVec3::Y * 1.62, DVec3::new(0.5, 64.0, 10.5)).pitch;
    assert!(down > 0.0, "{down}");
}

#[test]
fn vec2_reads_two_axes_and_never_a_height() {
    let world = |x, z| Ok(PlaneCoordinates::World([x, z]));
    let local = |left, forwards| Ok(PlaneCoordinates::Local([left, forwards]));
    let argument = |error, at| Err(SyntaxError::argument(error, at));
    let mixed = |at| argument(CoordinatesError::PosMixed, at);
    let incomplete = |at| argument(CoordinatesError::Pos2dIncomplete, at);
    let cases = [
        ("1 2", world(absolute(1.5), absolute(2.5))),
        ("1.0 2", world(absolute(1.0), absolute(2.5))),
        ("~ ~-3", world(relative(0.0), relative(-3.0))),
        ("^ ^5", local(0.0, 5.0)),
        ("^1 ^", local(1.0, 0.0)),
        ("", incomplete(0)),
        ("1", incomplete(0)),
        ("^", incomplete(0)),
        ("1 ", argument(CoordinatesError::PosMissingDouble, 2)),
        ("^ ", argument(CoordinatesError::PosMissingDouble, 2)),
        ("~ ^", mixed(2)),
        ("^ ~", mixed(0)),
        (
            "1  2",
            Err(SyntaxError::library(LibraryError::ExpectedDouble, 2)),
        ),
        ("1 2 3", world(absolute(1.5), absolute(2.5))),
    ];
    for (input, expected) in cases {
        assert_eq!(read(&Vec2Argument::CENTERED, input).0, expected, "{input}");
    }
    assert_eq!(
        read(&Vec2Argument::EXACT, "5 5").0,
        Ok(PlaneCoordinates::World([absolute(5.0), absolute(5.0)]))
    );
    assert_eq!(read(&Vec2Argument::CENTERED, "1 2 3").1, 3);
}

#[test]
fn vec2_completes_x_and_z_only() {
    let cases: [(&str, &[&str]); 6] = [
        ("", &["~", "~ ~"]),
        ("1", &["1 ~"]),
        ("1 ", &["1 ~"]),
        ("1 2 ", &[]),
        ("^", &["^ ^"]),
        ("1x", &[]),
    ];
    for (input, expected) in cases {
        let mut out = Vec::<mcrs_command_syntax::Suggestion<'_, ()>>::new();
        Vec2Argument::CENTERED.suggest(&mut SuggestionBuilder::new(input, 0, &mut out));
        let texts: Vec<String> = SuggestionList::build(input, &mut out)
            .iter()
            .map(|(text, _)| text.chars().collect())
            .collect();
        assert_eq!(texts, expected, "{input}");
    }
}

#[test]
fn local_vec2_follows_the_yaw_and_ignores_the_height() {
    let origin = DVec3::new(10.5, 64.0, 10.5);
    let cases = [
        (0.0, [1.0, 2.0], Vec2::new(11.5, 12.5)),
        (90.0, [0.0, 2.0], Vec2::new(8.5, 10.5)),
    ];
    for (yaw, local, expected) in cases {
        let value = PlaneCoordinates::Local(local).position(origin, yaw);
        assert!(
            (value - expected).abs().max_element() < 1e-5,
            "{yaw} {value}"
        );
    }
    let shifted = PlaneCoordinates::World([relative(1.0), relative(0.0)]);
    assert_eq!(shifted.position(origin, 0.0), Vec2::new(11.5, 10.5));
}
