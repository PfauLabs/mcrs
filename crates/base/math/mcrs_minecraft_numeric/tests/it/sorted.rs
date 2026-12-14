use mcrs_minecraft_numeric::{SortKey, SortedVec};

type Entry = (u8, char);

struct ByFirst;

impl SortKey<'_, Entry> for ByFirst {
    type Key = u8;

    fn key(item: &Entry) -> u8 {
        item.0
    }
}

fn sorted(entries: &[Entry]) -> SortedVec<Entry, ByFirst> {
    entries.iter().copied().collect()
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
        let mut items = sorted(start);
        assert_eq!(items.insert(item), inserted, "{item:?}");
        assert_eq!(*items, *after, "{item:?}");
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
        let mut items = sorted(start);
        assert_eq!(items.upsert(item), old, "{item:?}");
        assert_eq!(*items, *after, "{item:?}");
    }
}

#[test]
fn inserts_among_equal_keys_go_after_or_before_them() {
    let mut after = SortedVec::<Entry, ByFirst>::default();
    let mut before = SortedVec::<Entry, ByFirst>::default();
    for item in [(3, 'a'), (1, 'b'), (3, 'c'), (2, 'd'), (3, 'e'), (1, 'f')] {
        after.insert_after_equal(item);
        before.insert_before_equal(item);
    }
    assert_eq!(
        *after,
        [(1, 'b'), (1, 'f'), (2, 'd'), (3, 'a'), (3, 'c'), (3, 'e')]
    );
    assert_eq!(
        *before,
        [(1, 'f'), (1, 'b'), (2, 'd'), (3, 'e'), (3, 'c'), (3, 'a')]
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
        let mut items = sorted(start);
        assert_eq!(items.remove(&wanted), removed, "{wanted}");
        assert_eq!(*items, *after, "{wanted}");
    }
}

#[test]
fn bulk_input_is_sorted_and_sorted_input_keeps_the_order_of_equal_keys() {
    let cases: [(&[Entry], &[Entry]); 3] = [
        (&[(5, 'a'), (1, 'b'), (3, 'c')], &[(1, 'b'), (3, 'c'), (5, 'a')]),
        (
            &[(1, 'z'), (1, 'a'), (2, 'y'), (2, 'b')],
            &[(1, 'z'), (1, 'a'), (2, 'y'), (2, 'b')],
        ),
        (&[], &[]),
    ];
    for (input, after) in cases {
        assert_eq!(*sorted(input), *after, "{input:?}");
        let from: SortedVec<Entry, ByFirst> = input.to_vec().into();
        assert_eq!(*from, *after, "{input:?}");
    }
    let mut items = sorted(&[(2, 'a'), (6, 'b')]);
    items.extend([(4, 'c'), (1, 'd')]);
    assert_eq!(*items, [(1, 'd'), (2, 'a'), (4, 'c'), (6, 'b')]);
}
