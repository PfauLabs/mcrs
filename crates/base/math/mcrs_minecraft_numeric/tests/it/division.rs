use core::num::{NonZeroI32, NonZeroU32, NonZeroUsize};

use mcrs_minecraft_numeric::Divisor;

const EDGES: [i32; 9] = [
    i32::MIN,
    i32::MIN + 1,
    -7,
    -1,
    0,
    1,
    7,
    i32::MAX - 1,
    i32::MAX,
];

fn floor_quotient(dividend: i32, divisor: i32) -> i64 {
    (f64::from(dividend) / f64::from(divisor)).floor() as i64
}

#[test]
fn signed_floor_division_rounds_toward_negative_infinity_at_the_edges() {
    for divisor in EDGES.into_iter().filter(|&divisor| divisor != 0) {
        let signed: Divisor<NonZeroI32> =
            Divisor::<NonZeroI32>::new(NonZeroI32::new(divisor).unwrap());
        for dividend in EDGES {
            let quotient = floor_quotient(dividend, divisor);
            let remainder = i64::from(dividend) - quotient * i64::from(divisor);
            assert_eq!(
                signed.checked_floor_div(dividend),
                i32::try_from(quotient).ok(),
                "{dividend} / {divisor}"
            );
            assert_eq!(
                i64::from(signed.floor_mod(dividend)),
                remainder,
                "{dividend} mod {divisor}"
            );
            if let Some(positive) = Divisor::positive(divisor) {
                assert_eq!(
                    i64::from(positive.floor_div(dividend)),
                    quotient,
                    "{dividend} / {divisor}"
                );
                assert_eq!(
                    i64::from(positive.floor_mod(dividend)),
                    remainder,
                    "{dividend} mod {divisor}"
                );
            }
        }
    }
}

#[test]
fn a_positive_divisor_rejects_zero_and_negative_values() {
    let rejected: [Option<Divisor<NonZeroU32>>; 3] = [
        Divisor::positive(0),
        Divisor::positive(-1),
        Divisor::positive(i32::MIN),
    ];
    assert_eq!(rejected, [None; 3]);
    assert_eq!(
        Divisor::positive(i32::MAX).map(Divisor::<NonZeroU32>::get),
        Some(i32::MAX)
    );
}

#[test]
fn div_ceil_rounds_up_without_overflow() {
    let cases = [
        (0, 1, 0),
        (0, 7, 0),
        (1, 7, 1),
        (7, 7, 1),
        (8, 7, 2),
        (usize::MAX, 1, usize::MAX),
        (usize::MAX, 2, 1 << (usize::BITS - 1)),
        (usize::MAX, usize::MAX, 1),
        (5, usize::MAX, 1),
    ];
    for (value, divisor, quotient) in cases {
        let divisor = Divisor::<NonZeroUsize>::new(NonZeroUsize::new(divisor).unwrap());
        assert_eq!(divisor.div_ceil(value), quotient, "{value}/{divisor:?}");
    }
}
