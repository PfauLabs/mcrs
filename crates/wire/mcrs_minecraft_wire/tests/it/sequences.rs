use crate::support::{
    Kind, borrows_from, decoded, encoded, every_prefix_is_short, prefixed, round_trip, whole,
};

#[test]
fn a_sequence_is_a_var_int_count_and_then_its_elements() {
    let bytes = [2, 0, 1, 0, 2];
    round_trip(&vec![1_u16, 2], &bytes);
    round_trip(&Box::<[u16]>::from([1, 2]), &bytes);
    assert_eq!(encoded(&[1_u16, 2][..]).as_deref(), Ok(&bytes[..]));
    every_prefix_is_short::<Vec<u16>>(&bytes);
    every_prefix_is_short::<Box<[u16]>>(&bytes);

    round_trip(&Vec::<u16>::new(), &[0]);
    round_trip(&vec![3_u8, 4], &[2, 3, 4]);
    round_trip(&vec![-1_i8, 1], &[2, 0xff, 1]);
    round_trip(&vec![true, false], &[2, 1, 0]);
    round_trip(&vec![vec![1_u8], vec![]], &[2, 1, 1, 0]);
    round_trip(&vec![String::from("a")], b"\x01\x01a");
}

#[test]
fn a_sequence_has_no_limit_of_its_own() {
    let long = vec![7_u8; 40_000];
    round_trip(&long, &prefixed(40_000, &long));
}

#[test]
fn a_borrowed_byte_slice_points_into_the_input() {
    let input = [2_u8, 8, 9, 10];
    let (bytes, rest) = decoded::<&[u8]>(&input).unwrap();
    assert_eq!((bytes, rest), (&input[1..3], &input[3..]));
    assert!(borrows_from(bytes, &input));
    every_prefix_is_short::<&[u8]>(&input[..3]);

    let (signed, rest) = decoded::<&[i8]>(&input).unwrap();
    assert_eq!((signed, rest), (&[8_i8, 9][..], &input[3..]));
    assert_eq!(signed.as_ptr().cast::<u8>(), input[1..].as_ptr());
    every_prefix_is_short::<&[i8]>(&input[..3]);
}

#[test]
fn a_count_below_zero_or_past_the_input_is_refused() {
    let cases: [(Vec<u8>, Kind); 5] = [
        (prefixed(-1, &[0; 8]), Kind::NegativeLength(-1)),
        (prefixed(i32::MIN, &[]), Kind::NegativeLength(i32::MIN)),
        (prefixed(i32::MAX, &[0; 8]), Kind::UnexpectedEnd),
        (prefixed(9, &[0; 8]), Kind::UnexpectedEnd),
        (vec![0xff; 5], Kind::VarIntTooLong),
    ];
    for (bytes, kind) in &cases {
        assert_eq!(whole::<Vec<u8>>(bytes).as_ref(), Err(kind), "{bytes:02x?}");
        assert_eq!(whole::<Vec<u64>>(bytes).as_ref(), Err(kind), "{bytes:02x?}");
        assert_eq!(
            whole::<Box<[u8]>>(bytes).as_ref(),
            Err(kind),
            "{bytes:02x?}"
        );
        assert_eq!(whole::<&[u8]>(bytes).as_ref(), Err(kind), "{bytes:02x?}");
    }
}

#[test]
fn an_element_that_fails_gives_its_own_kind() {
    assert_eq!(
        whole::<Vec<String>>(&[2, 1, 0xff, 0]),
        Err(Kind::InvalidUtf8)
    );
    assert_eq!(
        whole::<Vec<Vec<u8>>>(&[1, 0xff, 0xff, 0xff, 0xff, 0x0f]),
        Err(Kind::NegativeLength(-1))
    );
}
