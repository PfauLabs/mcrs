use mcrs_minecraft_numeric::{
    insert_after_equal, insert_sorted_by_key, remove_by_key, upsert_by_key,
};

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
