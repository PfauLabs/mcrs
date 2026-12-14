use core::num::{NonZeroU32, NonZeroU64, NonZeroUsize};

use mcrs_minecraft_numeric::{
    div_ceil_u64, div_ceil_usize, floor_div_by, floor_div_by_i64, floor_mod_by, floor_mod_by_i64,
};

#[test]
fn div_ceil_rounds_up_without_overflow() {
    let cases = [
        (0, 1, 0),
        (0, 7, 0),
        (1, 7, 1),
        (7, 7, 1),
        (8, 7, 2),
        (u64::MAX, 1, u64::MAX),
        (u64::MAX, 2, 1 << 63),
        (u64::MAX, u64::MAX, 1),
        (5, u64::MAX, 1),
    ];
    for (value, divisor, quotient) in cases {
        assert_eq!(
            div_ceil_u64(value, NonZeroU64::new(divisor).unwrap()),
            quotient,
            "{value}/{divisor}"
        );
        let value = usize::try_from(value).unwrap();
        let divisor = NonZeroUsize::new(usize::try_from(divisor).unwrap()).unwrap();
        assert_eq!(
            div_ceil_usize(value, divisor) as u64,
            quotient,
            "{value}/{divisor}"
        );
    }
}

#[test]
fn floor_division_rounds_toward_negative_infinity() {
    let cases: [(i32, u32, i32, u32); 12] = [
        (0, 16, 0, 0),
        (15, 16, 0, 15),
        (16, 16, 1, 0),
        (-1, 16, -1, 15),
        (-16, 16, -1, 0),
        (-17, 16, -2, 15),
        (7, 1, 7, 0),
        (-7, 1, -7, 0),
        (i32::MIN, 16, -(1 << 27), 0),
        (i32::MIN, 1, i32::MIN, 0),
        (i32::MAX, 1, i32::MAX, 0),
        (-5, 3_000_000_000, -1, 2_999_999_995),
    ];
    for (value, divisor, quotient, remainder) in cases {
        let narrow = NonZeroU32::new(divisor).unwrap();
        assert_eq!(floor_div_by(value, narrow), quotient, "{value}/{divisor}");
        assert_eq!(floor_mod_by(value, narrow), remainder, "{value}%{divisor}");
        let wide = NonZeroU64::from(narrow);
        let value = i64::from(value);
        assert_eq!(
            floor_div_by_i64(value, wide),
            i64::from(quotient),
            "{value}/{divisor} wide"
        );
        assert_eq!(
            floor_mod_by_i64(value, wide),
            u64::from(remainder),
            "{value}%{divisor} wide"
        );
    }
    let wide_cases: [(i64, u64, i64, u64); 4] = [
        (i64::MIN, 1, i64::MIN, 0),
        (i64::MIN, u64::MAX, -1, u64::MAX - (1 << 63)),
        (i64::MAX, u64::MAX, 0, i64::MAX as u64),
        (-1, u64::MAX, -1, u64::MAX - 1),
    ];
    for (value, divisor, quotient, remainder) in wide_cases {
        let divisor = NonZeroU64::new(divisor).unwrap();
        assert_eq!(
            floor_div_by_i64(value, divisor),
            quotient,
            "{value}/{divisor}"
        );
        assert_eq!(
            floor_mod_by_i64(value, divisor),
            remainder,
            "{value}%{divisor}"
        );
    }
}
