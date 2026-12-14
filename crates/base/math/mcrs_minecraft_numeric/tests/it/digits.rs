use mcrs_minecraft_numeric::{hex_value, parse_hex_u32};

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
