use mcrs_minecraft_numeric::{
    insert_after_equal, insert_after_equal_deque, insert_before_equal_deque, insert_sorted_by_key,
    remove_by_key, upsert_by, upsert_by_key,
};
use std::collections::VecDeque;

type Entry = (u8, char);

fn key(entry: &Entry) -> u8 {
    entry.0
}

#[test]
fn sorted_insert_keeps_order_and_set_semantics() {
    let cases: [(&[Entry], Entry, bool, &[Entry]); 5] = [
        (&[], (5, 'a'), true, &[(5, 'a')]),
        (
            &[(2, 'a'), (8, 'b')],
            (1, 'c'),
            true,
            &[(1, 'c'), (2, 'a'), (8, 'b')],
        ),
        (
            &[(2, 'a'), (8, 'b')],
            (5, 'c'),
            true,
            &[(2, 'a'), (5, 'c'), (8, 'b')],
        ),
        (
            &[(2, 'a'), (8, 'b')],
            (9, 'c'),
            true,
            &[(2, 'a'), (8, 'b'), (9, 'c')],
        ),
        (
            &[(2, 'a'), (8, 'b')],
            (2, 'z'),
            false,
            &[(2, 'a'), (8, 'b')],
        ),
    ];
    for (start, item, inserted, after) in cases {
        let mut items = start.to_vec();
        assert_eq!(
            insert_sorted_by_key(&mut items, item, key),
            inserted,
            "{item:?}"
        );
        assert_eq!(items, after, "{item:?}");
    }
}

#[test]
fn sorted_upsert_replaces_the_equal_key_and_returns_the_old_entry() {
    let cases: [(&[Entry], Entry, Option<Entry>, &[Entry]); 4] = [
        (&[], (5, 'a'), None, &[(5, 'a')]),
        (
            &[(2, 'a'), (8, 'b')],
            (5, 'c'),
            None,
            &[(2, 'a'), (5, 'c'), (8, 'b')],
        ),
        (
            &[(2, 'a'), (8, 'b')],
            (8, 'z'),
            Some((8, 'b')),
            &[(2, 'a'), (8, 'z')],
        ),
        (
            &[(2, 'a'), (8, 'b')],
            (2, 'z'),
            Some((2, 'a')),
            &[(2, 'z'), (8, 'b')],
        ),
    ];
    for (start, item, old, after) in cases {
        let mut items = start.to_vec();
        assert_eq!(upsert_by_key(&mut items, item, key), old, "{item:?}");
        assert_eq!(items, after, "{item:?}");
    }
}

#[test]
fn insert_after_equal_is_first_in_first_out_among_equal_keys() {
    let mut items = Vec::new();
    for item in [(3, 'a'), (1, 'b'), (3, 'c'), (2, 'd'), (3, 'e'), (1, 'f')] {
        insert_after_equal(&mut items, item, key);
    }
    assert_eq!(
        items,
        [(1, 'b'), (1, 'f'), (2, 'd'), (3, 'a'), (3, 'c'), (3, 'e')]
    );
}

#[test]
fn sorted_remove_takes_the_equal_key_and_keeps_the_rest_in_order() {
    let cases: [(&[Entry], u8, Option<Entry>, &[Entry]); 6] = [
        (&[], 5, None, &[]),
        (&[(2, 'a'), (8, 'b')], 5, None, &[(2, 'a'), (8, 'b')]),
        (&[(2, 'a'), (8, 'b')], 9, None, &[(2, 'a'), (8, 'b')]),
        (
            &[(2, 'a'), (5, 'b'), (8, 'c'), (9, 'd')],
            2,
            Some((2, 'a')),
            &[(5, 'b'), (8, 'c'), (9, 'd')],
        ),
        (
            &[(2, 'a'), (5, 'b'), (8, 'c'), (9, 'd')],
            5,
            Some((5, 'b')),
            &[(2, 'a'), (8, 'c'), (9, 'd')],
        ),
        (
            &[(2, 'a'), (5, 'b'), (8, 'c'), (9, 'd')],
            9,
            Some((9, 'd')),
            &[(2, 'a'), (5, 'b'), (8, 'c')],
        ),
    ];
    for (start, wanted, removed, after) in cases {
        let mut items = start.to_vec();
        assert_eq!(remove_by_key(&mut items, &wanted, key), removed, "{wanted}");
        assert_eq!(items, after, "{wanted}");
    }
}

#[test]
fn deque_inserts_place_the_item_around_equal_keys() {
    let start = [(1, 'a'), (3, 'b'), (3, 'c'), (5, 'd')];
    let cases: [(Entry, &[Entry], &[Entry]); 4] = [
        (
            (3, 'z'),
            &[(1, 'a'), (3, 'b'), (3, 'c'), (3, 'z'), (5, 'd')],
            &[(1, 'a'), (3, 'z'), (3, 'b'), (3, 'c'), (5, 'd')],
        ),
        (
            (0, 'z'),
            &[(0, 'z'), (1, 'a'), (3, 'b'), (3, 'c'), (5, 'd')],
            &[(0, 'z'), (1, 'a'), (3, 'b'), (3, 'c'), (5, 'd')],
        ),
        (
            (9, 'z'),
            &[(1, 'a'), (3, 'b'), (3, 'c'), (5, 'd'), (9, 'z')],
            &[(1, 'a'), (3, 'b'), (3, 'c'), (5, 'd'), (9, 'z')],
        ),
        (
            (4, 'z'),
            &[(1, 'a'), (3, 'b'), (3, 'c'), (4, 'z'), (5, 'd')],
            &[(1, 'a'), (3, 'b'), (3, 'c'), (4, 'z'), (5, 'd')],
        ),
    ];
    for (item, after_equal, before_equal) in cases {
        let mut items: VecDeque<Entry> = start.into_iter().collect();
        insert_after_equal_deque(&mut items, item, key);
        assert_eq!(items, after_equal, "after {item:?}");
        let mut items: VecDeque<Entry> = start.into_iter().collect();
        insert_before_equal_deque(&mut items, item, key);
        assert_eq!(items, before_equal, "before {item:?}");
    }
    let mut empty = VecDeque::new();
    insert_after_equal_deque(&mut empty, (2, 'a'), key);
    assert_eq!(empty, [(2, 'a')]);
}

#[test]
fn upsert_by_compares_through_a_borrowed_key() {
    let mut items: Vec<(&str, u8)> = Vec::new();
    let compare = |left: &(&str, u8), right: &(&str, u8)| left.0.cmp(right.0);
    assert_eq!(upsert_by(&mut items, ("b", 1), compare), None);
    assert_eq!(upsert_by(&mut items, ("a", 2), compare), None);
    assert_eq!(upsert_by(&mut items, ("c", 3), compare), None);
    assert_eq!(upsert_by(&mut items, ("b", 4), compare), Some(("b", 1)));
    assert_eq!(items, [("a", 2), ("b", 4), ("c", 3)]);
}
