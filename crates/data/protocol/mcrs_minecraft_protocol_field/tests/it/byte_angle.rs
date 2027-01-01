use mcrs_minecraft_protocol::{Decode, Encode};
use mcrs_minecraft_protocol_field::ByteAngle;

#[test]
fn an_angle_wraps_at_a_full_turn_and_saturates_outside_the_integers() {
    for (degrees, byte) in [
        (90.0, 64),
        (180.0, 128),
        (-180.0, 128),
        (360.0, 0),
        (-360.0, 0),
        (450.0, 64),
        (-90.0, 192),
        (-0.5, 255),
        (f32::NAN, 0),
        (f32::INFINITY, 255),
        (f32::NEG_INFINITY, 0),
        (1e30, 255),
        (-1e30, 0),
    ] {
        assert_eq!(
            ByteAngle::from_degrees(degrees),
            ByteAngle(byte),
            "{degrees}"
        );
    }
}

#[test]
fn every_byte_survives_the_way_through_degrees() {
    for byte in 0..=u8::MAX {
        let angle = ByteAngle(byte);
        assert_eq!(ByteAngle::from_degrees(angle.to_degrees()), angle);
    }
}

#[test]
fn an_angle_prints_in_degrees() {
    for (byte, text) in [
        (0, "0°"),
        (64, "90°"),
        (127, "178.59375°"),
        (128, "-180°"),
        (255, "-1.40625°"),
    ] {
        assert_eq!(ByteAngle(byte).to_string(), text);
        assert_eq!(format!("{:?}", ByteAngle(byte)), text);
    }
}

#[test]
fn an_angle_is_one_byte_on_the_wire() {
    let mut bytes = Vec::new();
    ByteAngle(200).encode(&mut bytes).unwrap();
    assert_eq!(bytes, [200]);
    let mut reader = &[200, 1][..];
    assert_eq!(ByteAngle::decode(&mut reader).unwrap(), ByteAngle(200));
    assert_eq!(reader, [1]);
    assert!(ByteAngle::decode(&mut &[][..]).is_err());
}
