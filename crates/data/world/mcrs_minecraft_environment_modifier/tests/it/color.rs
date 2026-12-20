use mcrs_minecraft_environment_modifier::{
    argb, byte, hex_argb, hex_rgb, pack_argb, pack_rgb, rgb,
};

#[test]
fn enva_type_002_hex_forms_have_an_exact_count_of_digits() {
    let rows: [(&str, Option<u32>, Option<u32>); 7] = [
        ("#78a7ff", Some(0x78_a7ff), None),
        ("#78A7FF", Some(0x78_a7ff), None),
        ("#ff112233", None, Some(0xff11_2233)),
        ("78a7ff", None, None),
        ("#78a7f", None, None),
        ("#78a7fg", None, None),
        ("#+78a7f", None, None),
    ];
    for (text, rgb_bits, argb_bits) in rows {
        assert_eq!(hex_rgb(text), rgb_bits.map(rgb), "{text} as rgb");
        assert_eq!(hex_argb(text), argb_bits.map(argb), "{text} as argb");
    }
}

#[test]
fn enva_type_002_and_003_channels_read_and_write() {
    assert_eq!(rgb(0x78_a7ff), [120.0 / 255.0, 167.0 / 255.0, 1.0]);
    assert_eq!(pack_argb(argb(2_130_706_432)), 0x7f00_0000);
    let rows: [(f32, u8); 6] = [
        (0.5, 127),
        (0.25, 63),
        (1.5, 255),
        (-0.5, 0),
        (f32::NAN, 0),
        (1.0, 255),
    ];
    for (channel, expected) in rows {
        assert_eq!(byte(channel), expected, "{channel}");
    }
    for value in 0..=255u32 {
        let packed = value << 16 | value << 8 | value;
        assert_eq!(pack_rgb(rgb(packed)), packed, "byte {value}");
    }
}
