use mcrs_minecraft_nbt::positive_zero_in_place;

const NEGATIVE_FLOAT: [u8; 4] = [0x80, 0, 0, 0];
const NEGATIVE_DOUBLE: [u8; 8] = [0x80, 0, 0, 0, 0, 0, 0, 0];

fn tag(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn the_pass_turns_each_negative_zero_float_or_double_into_positive_zero_and_keeps_the_rest() {
    let cases = [
        (
            tag(&[&[0x0a, 0x05, 0, 1, b'a'], &NEGATIVE_FLOAT, &[0]]),
            tag(&[&[0x0a, 0x05, 0, 1, b'a'], &[0; 4], &[0]]),
        ),
        (
            tag(&[&[0x0a, 0x06, 0, 1, b'a'], &NEGATIVE_DOUBLE, &[0]]),
            tag(&[&[0x0a, 0x06, 0, 1, b'a'], &[0; 8], &[0]]),
        ),
        (tag(&[&[0x05], &NEGATIVE_FLOAT]), tag(&[&[0x05], &[0; 4]])),
        (
            tag(&[
                &[0x0a, 0x09, 0, 1, b'l', 0x05, 0, 0, 0, 2, 0x3f, 0x80, 0, 0],
                &NEGATIVE_FLOAT,
                &[0],
            ]),
            tag(&[
                &[0x0a, 0x09, 0, 1, b'l', 0x05, 0, 0, 0, 2, 0x3f, 0x80, 0, 0],
                &[0; 4],
                &[0],
            ]),
        ),
        (
            tag(&[
                &[0x0a, 0x0a, 0, 1, b'c', 0x05, 0, 1, b'f'],
                &NEGATIVE_FLOAT,
                &[0, 0],
            ]),
            tag(&[
                &[0x0a, 0x0a, 0, 1, b'c', 0x05, 0, 1, b'f'],
                &[0; 4],
                &[0, 0],
            ]),
        ),
        (
            tag(&[
                &[0x09, 0x0a, 0, 0, 0, 2, 0],
                &[0x06, 0, 1, b'd'],
                &NEGATIVE_DOUBLE,
                &[0],
            ]),
            tag(&[
                &[0x09, 0x0a, 0, 0, 0, 2, 0],
                &[0x06, 0, 1, b'd'],
                &[0; 8],
                &[0],
            ]),
        ),
    ];
    for (input, expected) in cases {
        let mut bytes = input.clone();
        let passed = positive_zero_in_place(&mut bytes);
        assert!(passed.is_ok(), "{input:02x?}: {passed:?}");
        assert_eq!(bytes, expected, "{input:02x?}");
    }
}

#[test]
fn the_pass_keeps_bytes_of_negative_zero_that_are_no_float_or_double() {
    let cases = [
        tag(&[&[0x0a, 0x03, 0, 1, b'i'], &NEGATIVE_FLOAT, &[0]]),
        tag(&[&[0x0a, 0x04, 0, 1, b'l'], &NEGATIVE_DOUBLE, &[0]]),
        tag(&[&[0x0a, 0x08, 0, 1, b's', 0, 4], &NEGATIVE_FLOAT, &[0]]),
        tag(&[&[0x0a, 0x0b, 0, 1, b'a', 0, 0, 0, 1], &NEGATIVE_FLOAT, &[0]]),
        tag(&[&[0x0a, 0x05, 0, 1, b'n', 0x80, 0, 0, 1, 0]]),
    ];
    for input in cases {
        let mut bytes = input.clone();
        let passed = positive_zero_in_place(&mut bytes);
        assert!(passed.is_ok(), "{input:02x?}: {passed:?}");
        assert_eq!(bytes, input, "{input:02x?}");
    }
}

#[test]
fn the_pass_refuses_a_truncated_tag() {
    let mut bytes = vec![0x0a, 0x05, 0, 1, b'a', 0x80, 0];
    assert!(
        positive_zero_in_place(&mut bytes).is_err(),
        "the float payload is cut short"
    );
}
