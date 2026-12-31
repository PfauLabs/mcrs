use mcrs_test_alloc::largest_request;

use crate::support::{Kind, prefixed, whole};

#[test]
fn a_declared_count_reserves_no_more_than_the_input_can_hold() {
    let short = prefixed(1 << 30, &[0; 10]);
    let (result, largest) = largest_request(|| whole::<Vec<u64>>(&short));
    assert_eq!(result, Err(Kind::UnexpectedEnd));
    assert!(largest <= 1024, "{largest}");

    let wide = prefixed(100_000, &vec![0; 100_000]);
    let (result, largest) = largest_request(|| whole::<Vec<u128>>(&wide));
    assert_eq!(result, Err(Kind::UnexpectedEnd));
    assert!(largest <= 1024 * 1024, "{largest}");
}
