use std::collections::HashMap;

use mcrs_test_alloc::largest_request;
use serde::de::IgnoredAny;

use crate::support::{
    AnyTag, OverBudget, forwards, keeps, walks_within, within_budget, within_default_budget,
};

const A_MEGABYTE: usize = 1 << 20;

const BYTES: u64 = 2_097_152;
const TAGS: u64 = 262_144;

fn sized(kind: &[u8], declared: i32, data: usize) -> Vec<u8> {
    let mut bytes = kind.to_vec();
    bytes.extend_from_slice(&declared.to_be_bytes());
    bytes.resize(bytes.len() + data, 0);
    bytes
}

#[test]
fn the_reader_vectors_pass_up_to_the_budget_and_stop_one_past_it() {
    let n = 2_097_152;
    let cases = [
        (sized(&[7], n, 2_097_152), true),
        (sized(&[7], n + 1, 2_097_153), false),
        (sized(&[11], i32::MAX, 0), false),
        (sized(&[9, 10], 600_000, 600_000), false),
        (sized(&[9, 1], 262_143, 262_143), true),
        (sized(&[9, 1], 262_144, 262_144), false),
    ];
    for (index, (bytes, passes)) in cases.iter().enumerate() {
        let expected = if *passes { Ok(true) } else { Err(OverBudget) };
        assert_eq!(
            within_budget(BYTES, TAGS, || keeps(bytes)),
            expected,
            "{index}"
        );
        assert_eq!(
            within_budget(BYTES, TAGS, || forwards(bytes)),
            expected,
            "{index}"
        );
        let cut = index == 2;
        assert_eq!(
            walks_within::<AnyTag>(BYTES, TAGS, bytes),
            if cut { Ok(false) } else { expected },
            "{index}"
        );
    }
}

#[test]
fn a_truncated_array_past_the_budget_is_a_budget_error_and_not_an_allocation() {
    let bytes = sized(&[11], i32::MAX, 0);
    let (read, largest) = largest_request(|| within_budget(BYTES, TAGS, || keeps(&bytes)));
    assert_eq!(read, Err(OverBudget));
    assert!(largest < A_MEGABYTE, "{largest}");
    let (read, largest) = largest_request(|| walks_within::<AnyTag>(BYTES, TAGS, &bytes));
    assert_eq!(read, Ok(false));
    assert!(largest < A_MEGABYTE, "{largest}");
}

#[test]
fn the_reader_reads_no_value_past_the_budget_before_it_refuses() {
    let megabytes = sized(&[7], 4 << 20, 4 << 20);
    let words = sized(&[9, 4], 1 << 19, 4 << 20);
    let mut entries = vec![10];
    for name in 0..100_000_u32 {
        entries.extend([10, 0, 4]);
        entries.extend(name.to_be_bytes().map(|byte| byte & 0x7F));
        entries.push(0);
    }
    entries.push(0);
    for (bytes, tags) in [(&megabytes, TAGS), (&words, 1 << 20), (&entries, 100)] {
        let (read, largest) = largest_request(|| walks_within::<AnyTag>(BYTES, tags, bytes));
        assert_eq!(read, Err(OverBudget));
        assert!(largest < A_MEGABYTE, "{largest}");
    }
}

#[test]
fn a_compound_is_charged_its_kind_bytes_name_and_data_on_every_read_path() {
    let bytes = [10, 7, 0, 1, b'a', 0, 0, 0, 3, 1, 2, 3, 0];
    let serde =
        |bytes_limit, tags| walks_within::<HashMap<String, IgnoredAny>>(bytes_limit, tags, &bytes);
    assert_eq!(within_budget(7, 2, || keeps(&bytes)), Ok(true));
    assert_eq!(within_budget(7, 2, || forwards(&bytes)), Ok(true));
    assert_eq!(serde(7, 2), Ok(true));
    for (bytes_limit, tags) in [(6, 2), (7, 1)] {
        assert_eq!(
            within_budget(bytes_limit, tags, || keeps(&bytes)),
            Err(OverBudget)
        );
        assert_eq!(
            within_budget(bytes_limit, tags, || forwards(&bytes)),
            Err(OverBudget)
        );
        assert_eq!(serde(bytes_limit, tags), Err(OverBudget));
    }
}

#[test]
fn a_list_of_wrapped_values_is_charged_once_on_the_serde_path() {
    let bytes = [9, 10, 0, 0, 0, 2, 1, 0, 0, 1, 0, 1, 0, 0, 2, 0];
    let serde = |bytes_limit, tags| walks_within::<Vec<i8>>(bytes_limit, tags, &bytes);
    assert_eq!(within_budget(19, 5, || keeps(&bytes)), Ok(true));
    assert_eq!(serde(19, 5), Ok(true));
    for (bytes_limit, tags) in [(18, 5), (19, 4)] {
        assert_eq!(
            within_budget(bytes_limit, tags, || keeps(&bytes)),
            Err(OverBudget)
        );
        assert_eq!(serde(bytes_limit, tags), Err(OverBudget));
    }
}

#[test]
fn a_nested_scope_shares_the_budget_of_the_outer_one() {
    let bytes = sized(&[7], 4, 4);
    let read = within_budget(6, 2, || {
        let first = within_default_budget(|| keeps(&bytes));
        let second = keeps(&bytes);
        (first, second)
    });
    assert_eq!(read, Err(OverBudget));
}
