use core::num::NonZeroUsize;

use mcrs_minecraft_numeric::div_ceil_usize;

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
        let divisor = NonZeroUsize::new(divisor).unwrap();
        assert_eq!(
            div_ceil_usize(value, divisor),
            quotient,
            "{value}/{divisor}"
        );
    }
}
