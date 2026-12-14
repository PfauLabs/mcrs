use mcrs_minecraft_numeric::{base32hex_digit, hex_pair, hex_value, parse_hex_u32};

#[test]
fn hex_value_reads_both_cases_and_rejects_other_bytes() {
    let cases = [
        (b'0', Some(0)),
        (b'9', Some(9)),
        (b'a', Some(10)),
        (b'f', Some(15)),
        (b'A', Some(10)),
        (b'F', Some(15)),
        (b'g', None),
        (b'G', None),
        (b'/', None),
        (b':', None),
        (b'@', None),
        (b'`', None),
        (b'+', None),
        (b'-', None),
    ];
    for (byte, value) in cases {
        assert_eq!(hex_value(byte), value, "{}", byte as char);
    }
}

#[test]
fn parse_hex_u32_rejects_empty_input_signs_and_overflow() {
    let cases = [
        ("", None),
        ("0", Some(0)),
        ("ff", Some(255)),
        ("FfA0", Some(0xFFA0)),
        ("ffffffff", Some(u32::MAX)),
        ("000000000ffffffff", Some(u32::MAX)),
        ("100000000", None),
        ("+1", None),
        ("-1", None),
        ("1g", None),
        (" 1", None),
    ];
    for (text, value) in cases {
        assert_eq!(parse_hex_u32(text), value, "{text:?}");
    }
}

#[test]
fn hex_pair_and_base32hex_digit_write_every_digit() {
    let cases = [
        (0x00, *b"00"),
        (0x09, *b"09"),
        (0x0a, *b"0a"),
        (0xa0, *b"a0"),
        (0x5f, *b"5f"),
        (0xff, *b"ff"),
    ];
    for (byte, pair) in cases {
        assert_eq!(hex_pair(byte), pair, "{byte:#x}");
    }
    let alphabet = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
    for (value, digit) in (0u8..).zip(alphabet) {
        assert_eq!(base32hex_digit(value), *digit, "{value}");
        assert_eq!(
            base32hex_digit(value | 0xE0),
            *digit,
            "{value} with high bits"
        );
    }
}
