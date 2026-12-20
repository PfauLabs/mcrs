use mcrs_minecraft_environment_modifier::{
    Operation, argb_alpha_blend, argb_blend_to_gray, argb_multiply, float_alpha_blend,
    rgb_alpha_blend,
};

fn same(left: f32, right: f32) -> bool {
    left.to_bits() == right.to_bits() || (left.is_nan() && right.is_nan())
}

#[test]
fn enva_mod_003_float_modifiers_keep_the_sign_of_zero_and_spread_nan() {
    let rows: [(Operation, f32, f32, f32); 10] = [
        (Operation::Minimum, -0.0, 0.0, -0.0),
        (Operation::Minimum, 0.0, -0.0, -0.0),
        (Operation::Maximum, -0.0, 0.0, 0.0),
        (Operation::Maximum, 0.0, -0.0, 0.0),
        (Operation::Minimum, f32::NAN, 1.0, f32::NAN),
        (Operation::Maximum, 1.0, f32::NAN, f32::NAN),
        (Operation::Minimum, 2.0, -3.0, -3.0),
        (Operation::Add, 0.1, 0.2, 0.1 + 0.2),
        (Operation::Subtract, 1.0, 1.0, 0.0),
        (Operation::Multiply, -0.0, 5.0, -0.0),
    ];
    for (operation, subject, argument, expected) in rows {
        let actual = operation.float(subject, argument);
        assert!(
            actual.is_some_and(|actual| same(actual, expected)),
            "{operation} {subject} {argument}: {actual:?}, expected {expected}"
        );
    }
}

#[test]
fn enva_mod_003_float_alpha_blend_is_a_lerp() {
    let rows: [(f32, f32, f32, f32); 3] = [
        (2.0, 4.0, 0.5, 3.0),
        (2.0, 4.0, 0.0, 2.0),
        (2.0, 4.0, 1.0, 4.0),
    ];
    for (subject, value, alpha, expected) in rows {
        assert!(
            same(float_alpha_blend(subject, value, alpha), expected),
            "{subject} {value} {alpha}"
        );
    }
}

#[test]
fn enva_mod_004_integer_modifiers_wrap() {
    let rows: [(Operation, i32, i32, i32); 5] = [
        (Operation::Add, i32::MAX, 1, i32::MIN),
        (Operation::Subtract, i32::MIN, 1, i32::MAX),
        (Operation::Multiply, 0x4000_0000, 4, 0),
        (Operation::Minimum, 3, -7, -7),
        (Operation::Maximum, 3, -7, 3),
    ];
    for (operation, subject, argument, expected) in rows {
        assert_eq!(
            operation.integer(subject, argument),
            Some(expected),
            "{operation}"
        );
    }
}

#[test]
fn enva_mod_005_boolean_modifiers() {
    let rows: [(Operation, [bool; 4]); 6] = [
        (Operation::And, [false, false, false, true]),
        (Operation::Nand, [true, true, true, false]),
        (Operation::Or, [false, true, true, true]),
        (Operation::Nor, [true, false, false, false]),
        (Operation::Xor, [false, true, true, false]),
        (Operation::Xnor, [true, false, false, true]),
    ];
    let inputs = [(false, false), (false, true), (true, false), (true, true)];
    for (operation, expected) in rows {
        for ((subject, argument), expected) in inputs.into_iter().zip(expected) {
            assert_eq!(
                operation.boolean(subject, argument),
                Some(expected),
                "{operation} {subject} {argument}"
            );
        }
    }
}

#[test]
fn enva_mod_001_a_modifier_outside_its_type_gives_nothing() {
    let rows = [
        (Operation::And, "float"),
        (Operation::AlphaBlend, "float"),
        (Operation::Add, "boolean"),
        (Operation::Minimum, "rgb"),
        (Operation::Multiply, "argb with rgb"),
    ];
    for (operation, kind) in rows {
        let none = match kind {
            "float" => operation.float(1.0, 1.0).is_none(),
            "boolean" => operation.boolean(true, true).is_none(),
            "rgb" => operation.rgb([0.0; 3], [0.0; 3]).is_none(),
            _ => operation.argb_with_rgb([0.0; 4], [0.0; 3]).is_none(),
        };
        assert!(none, "{operation} on {kind}");
    }
}

#[test]
fn enva_mod_006_colour_modifiers() {
    let rows: [(&str, [f32; 4]); 6] = [
        ("rgb add clamps at one only", {
            let [r, g, b] = Operation::Add
                .rgb([0.8, -0.5, 0.2], [0.5, 0.1, 0.1])
                .unwrap_or_default();
            [r, g, b, 0.0]
        }),
        ("rgb subtract clamps at zero only", {
            let [r, g, b] = Operation::Subtract
                .rgb([1.5, 0.2, 0.2], [0.0, 0.5, 0.1])
                .unwrap_or_default();
            [r, g, b, 0.0]
        }),
        (
            "argb add keeps the alpha",
            Operation::Add
                .argb_with_rgb([0.1, 0.1, 0.1, 0.3], [0.1, 0.1, 0.1])
                .unwrap_or_default(),
        ),
        (
            "argb multiply includes the alpha",
            argb_multiply([0.5, 0.5, 0.5, 0.5], [0.5, 1.0, 0.0, 0.5]),
        ),
        (
            "argb alpha blend with alpha one is the argument",
            argb_alpha_blend([0.1, 0.2, 0.3, 0.4], [0.9, 0.8, 0.7, 1.0]),
        ),
        (
            "argb alpha blend with alpha half",
            argb_alpha_blend([0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 0.5]),
        ),
    ];
    let expected: [[f32; 4]; 6] = [
        [1.0, -0.4, 0.3, 0.0],
        [1.5, 0.0, 0.1, 0.0],
        [0.2, 0.2, 0.2, 0.3],
        [0.25, 0.5, 0.0, 0.25],
        [0.9, 0.8, 0.7, 1.0],
        [0.5, 0.5, 0.5, 1.0],
    ];
    for ((name, actual), expected) in rows.into_iter().zip(expected) {
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-6,
                "{name}: {actual} != {expected}"
            );
        }
    }
}

#[test]
fn enva_mod_006_rgb_alpha_blend_with_alpha_zero_keeps_the_subject() {
    let subject = [1.5, -0.5, 0.25];
    assert_eq!(rgb_alpha_blend(subject, [0.0, 0.0, 0.0, 0.0]), subject);
    assert_eq!(
        rgb_alpha_blend(subject, [0.0, 0.0, 0.0, 1.0]),
        [0.0, 0.0, 0.0]
    );
}

#[test]
fn enva_mod_007_blend_to_gray_keeps_the_alpha() {
    let gray = argb_blend_to_gray([1.0, 1.0, 1.0, 0.25], 0.5, 1.0);
    assert_eq!(gray, [0.5, 0.5, 0.5, 0.25]);
}

#[test]
fn operation_names_read_back() {
    let rows = [
        "override",
        "add",
        "subtract",
        "multiply",
        "minimum",
        "maximum",
        "alpha_blend",
        "blend_to_gray",
        "and",
        "nand",
        "or",
        "nor",
        "xor",
        "xnor",
        "append",
        "overlay",
    ];
    for name in rows {
        assert_eq!(Operation::from_name(name).map(Operation::name), Some(name));
    }
    assert_eq!(Operation::from_name("Add"), None);
}
