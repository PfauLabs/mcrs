use mcrs_minecraft_environment_modifier::{Bounds, Number};

#[test]
fn enva_map_002_numbers_read_as_floats_integers_and_booleans() {
    let rows: [(Number, f32, i32, bool); 9] = [
        (Number::Integer(0), 0.0, 0, false),
        (Number::Integer(-3), -3.0, -3, true),
        (Number::Integer(0x1_0000_0005), 4_294_967_300.0, 5, true),
        (Number::Float(-0.0), -0.0, 0, false),
        (Number::Float(2.9), 2.9, 2, true),
        (Number::Float(-2.9), -2.9, -2, true),
        (Number::Float(1e20), 1e20, i32::MAX, true),
        (Number::Float(-1e20), -1e20, i32::MIN, true),
        (Number::Float(f64::NAN), f32::NAN, 0, true),
    ];
    for (number, float, integer, boolean) in rows {
        let actual = number.float();
        assert!(
            actual.to_bits() == float.to_bits() || (actual.is_nan() && float.is_nan()),
            "{number:?} as a float: {actual}"
        );
        assert_eq!(number.integer(), integer, "{number:?} as an integer");
        assert_eq!(number.boolean(), boolean, "{number:?} as a boolean");
    }
}

#[test]
fn enva_type_004_and_enva_dev_003_range_check_and_sanitize() {
    let rows: [(Bounds, f32, bool, f32); 8] = [
        (Bounds::UNIT, -0.0, true, -0.0),
        (Bounds::UNIT, 0.0, true, 0.0),
        (Bounds::UNIT, 1.0, true, 1.0),
        (Bounds::UNIT, 1.5, false, 1.0),
        (Bounds::UNIT, -0.25, false, 0.0),
        (Bounds::UNIT, f32::NAN, false, f32::NAN),
        (Bounds::NON_NEGATIVE, f32::INFINITY, true, f32::INFINITY),
        (Bounds::NON_NEGATIVE, -8.0, false, 0.0),
    ];
    for (bounds, value, contains, sanitized) in rows {
        assert_eq!(
            bounds.contains(value),
            contains,
            "{bounds:?} contains {value}"
        );
        let actual = bounds.clamp(value);
        assert!(
            actual.to_bits() == sanitized.to_bits() || (actual.is_nan() && sanitized.is_nan()),
            "{bounds:?} sanitizes {value} to {actual}"
        );
    }
}
