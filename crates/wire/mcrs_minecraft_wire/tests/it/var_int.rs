use mcrs_minecraft_wire::{Decode, VarInt, VarLong};

use crate::support::{Kind, Outcome, decoded, encoded, every_prefix_is_short, round_trip};

const VAR_INTS: &[(i32, &[u8])] = &[
    (0, &[0x00]),
    (1, &[0x01]),
    (127, &[0x7f]),
    (128, &[0x80, 0x01]),
    (255, &[0xff, 0x01]),
    (16_383, &[0xff, 0x7f]),
    (16_384, &[0x80, 0x80, 0x01]),
    (2_097_151, &[0xff, 0xff, 0x7f]),
    (2_097_152, &[0x80, 0x80, 0x80, 0x01]),
    (268_435_455, &[0xff, 0xff, 0xff, 0x7f]),
    (268_435_456, &[0x80, 0x80, 0x80, 0x80, 0x01]),
    (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 0x07]),
    (-1, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
    (-128, &[0x80, 0xff, 0xff, 0xff, 0x0f]),
    (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
];

#[test]
fn a_var_int_has_one_shortest_form() {
    for &(value, bytes) in VAR_INTS {
        round_trip(&VarInt(value), bytes);
        every_prefix_is_short::<VarInt>(bytes);
        assert_eq!(VarInt(value).written_size(), bytes.len(), "{value}");
        assert!(bytes.len() <= VarInt::MAX_SIZE, "{value}");
    }
    const SIZE: usize = VarInt(300).written_size();
    assert_eq!((SIZE, VarInt::MAX_SIZE), (2, 5));
}

#[test]
fn a_var_int_reads_only_up_to_its_last_byte() {
    let cases: &[(&[u8], Outcome<(VarInt, &[u8])>)] = &[
        (&[0x01, 0x02], Ok((VarInt(1), &[0x02]))),
        (&[0x80, 0x01, 0xff], Ok((VarInt(128), &[0xff]))),
        (&[0x80, 0x00], Ok((VarInt(0), &[]))),
        (&[0xff, 0x00], Ok((VarInt(127), &[]))),
        (&[0x80, 0x80, 0x80, 0x80, 0x00], Ok((VarInt(0), &[]))),
        (&[0x81, 0x80, 0x80, 0x80, 0x00], Ok((VarInt(1), &[]))),
        (&[0x80, 0x80, 0x80, 0x80, 0x10], Err(Kind::VarIntTooLong)),
        (&[0xff, 0xff, 0xff, 0xff, 0x1f], Err(Kind::VarIntTooLong)),
        (&[0x80, 0x80, 0x80, 0x80, 0x40], Err(Kind::VarIntTooLong)),
        (&[0x80, 0x80, 0x80, 0x80, 0x70], Err(Kind::VarIntTooLong)),
        (&[0x80, 0x80, 0x80, 0x80, 0x80], Err(Kind::VarIntTooLong)),
        (&[0x80, 0x80, 0x80, 0x80, 0x8f], Err(Kind::VarIntTooLong)),
        (
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x01],
            Err(Kind::VarIntTooLong),
        ),
        (&[], Err(Kind::UnexpectedEnd)),
        (&[0x80], Err(Kind::UnexpectedEnd)),
        (&[0xff, 0xff, 0xff, 0xff], Err(Kind::UnexpectedEnd)),
    ];
    for (bytes, expected) in cases {
        assert_eq!(&decoded::<VarInt>(bytes), expected, "{bytes:02x?}");
    }
}

#[test]
fn a_var_long_has_one_shortest_form() {
    let mut cases = vec![
        (0, vec![0x00]),
        (1, vec![0x01]),
        (i64::from(i32::MAX), vec![0xff, 0xff, 0xff, 0xff, 0x07]),
        (i64::MAX, [&[0xff; 8][..], &[0x7f]].concat()),
        (-1, [&[0xff; 9][..], &[0x01]].concat()),
        (
            i64::from(i32::MIN),
            vec![0x80, 0x80, 0x80, 0x80, 0xf8, 0xff, 0xff, 0xff, 0xff, 0x01],
        ),
        (i64::MIN, [&[0x80; 9][..], &[0x01]].concat()),
    ];
    for groups in 1..=8 {
        let first = 1_i64 << (7 * groups);
        cases.push((first - 1, [vec![0xff; groups - 1], vec![0x7f]].concat()));
        cases.push((first, [vec![0x80; groups], vec![0x01]].concat()));
    }
    for (value, bytes) in &cases {
        round_trip(&VarLong(*value), bytes);
        every_prefix_is_short::<VarLong>(bytes);
        assert_eq!(VarLong(*value).written_size(), bytes.len(), "{value}");
    }
}

#[test]
fn a_var_long_reads_only_up_to_its_last_byte() {
    let after_nine = |tail: &[u8]| [&[0x80; 9][..], tail].concat();
    let cases: Vec<(Vec<u8>, Outcome<(VarLong, &[u8])>)> = vec![
        (vec![0x01, 0x02], Ok((VarLong(1), &[0x02]))),
        (vec![0x80, 0x00], Ok((VarLong(0), &[]))),
        (after_nine(&[0x00]), Ok((VarLong(0), &[]))),
        (after_nine(&[0x02]), Err(Kind::VarIntTooLong)),
        (after_nine(&[0x40]), Err(Kind::VarIntTooLong)),
        (after_nine(&[0x7e]), Err(Kind::VarIntTooLong)),
        (after_nine(&[0x7f]), Err(Kind::VarIntTooLong)),
        (after_nine(&[0x80]), Err(Kind::VarIntTooLong)),
        (after_nine(&[0x81]), Err(Kind::VarIntTooLong)),
        (after_nine(&[0x80, 0x01]), Err(Kind::VarIntTooLong)),
        (vec![], Err(Kind::UnexpectedEnd)),
        (vec![0x80], Err(Kind::UnexpectedEnd)),
        (vec![0xff; 9], Err(Kind::UnexpectedEnd)),
    ];
    for (bytes, expected) in &cases {
        assert_eq!(&decoded::<VarLong>(bytes), expected, "{bytes:02x?}");
    }
}

#[test]
fn a_failed_var_number_does_not_move_the_input() {
    fn input_after_failure<'a, T: Decode<'a>>(bytes: &'a [u8]) -> Option<&'a [u8]> {
        let mut input = bytes;
        T::decode(&mut input).is_err().then_some(input)
    }
    let var_ints: &[&[u8]] = &[
        &[0x80],
        &[0xff, 0xff, 0xff, 0xff],
        &[0x80, 0x80, 0x80, 0x80, 0x10, 0x01],
        &[0x80, 0x80, 0x80, 0x80, 0x80, 0x01],
    ];
    for &bytes in var_ints {
        assert_eq!(
            input_after_failure::<VarInt>(bytes),
            Some(bytes),
            "{bytes:02x?}"
        );
    }
    let var_longs: &[&[u8]] = &[&[0x80], &[0xff; 9], &[0xff; 11]];
    for &bytes in var_longs {
        assert_eq!(
            input_after_failure::<VarLong>(bytes),
            Some(bytes),
            "{bytes:02x?}"
        );
    }
}

#[test]
fn every_bit_width_round_trips_in_its_written_size() {
    for shift in 0..64 {
        let bit = 1_i64 << shift;
        for value in [bit, bit.wrapping_sub(1), bit.wrapping_neg()] {
            let bytes = encoded(&VarLong(value)).unwrap();
            round_trip(&VarLong(value), &bytes);
            assert_eq!(VarLong(value).written_size(), bytes.len(), "{value}");

            let value = value as i32;
            let bytes = encoded(&VarInt(value)).unwrap();
            round_trip(&VarInt(value), &bytes);
            assert_eq!(VarInt(value).written_size(), bytes.len(), "{value}");
        }
    }
}

#[test]
fn a_var_number_converts_to_and_from_its_integer() {
    let mut value = VarInt::from(-7_i32);
    *value += 8;
    assert_eq!((value, *value, i32::from(value)), (VarInt(1), 1, 1));
    assert_eq!(VarInt::from(200_u8), VarInt(200));
    assert_eq!(VarInt::default(), VarInt(0));
    assert!(VarInt(-1) < VarInt(0));

    let value = VarLong::from(-7_i64);
    assert_eq!((value, i64::from(value)), (VarLong(-7), -7));
    assert_eq!(VarLong::default(), VarLong(0));
    assert!(VarLong(-1) < VarLong(0));
}

#[test]
fn serde_reads_a_var_number_as_a_bare_integer() {
    assert_eq!(serde_json::to_string(&VarInt(-3)).unwrap(), "-3");
    assert_eq!(serde_json::from_str::<VarInt>("-3").unwrap(), VarInt(-3));
    assert_eq!(
        serde_json::to_string(&VarLong(1 << 40)).unwrap(),
        "1099511627776"
    );
    assert_eq!(
        serde_json::from_str::<VarLong>("1099511627776").unwrap(),
        VarLong(1 << 40)
    );
}
