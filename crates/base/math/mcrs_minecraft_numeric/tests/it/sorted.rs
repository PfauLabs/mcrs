use mcrs_minecraft_numeric::{Inserted, OnEqual, SortKey, SortedVec};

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
fn sorted_insert_places_the_item_and_settles_an_equal_key_as_asked() {
    let start: &[Entry] = &[(2, 'a'), (5, 'b'), (5, 'c'), (8, 'd')];
    let cases: [(Entry, OnEqual, Inserted<Entry>, &[Entry]); 7] = [
        (
            (1, 'z'),
            OnEqual::Keep,
            Inserted::Added,
            &[(1, 'z'), (2, 'a'), (5, 'b'), (5, 'c'), (8, 'd')],
        ),
        (
            (9, 'z'),
            OnEqual::Replace,
            Inserted::Added,
            &[(2, 'a'), (5, 'b'), (5, 'c'), (8, 'd'), (9, 'z')],
        ),
        (
            (3, 'z'),
            OnEqual::After,
            Inserted::Added,
            &[(2, 'a'), (3, 'z'), (5, 'b'), (5, 'c'), (8, 'd')],
        ),
        (
            (5, 'z'),
            OnEqual::Keep,
            Inserted::Kept((5, 'z')),
            &[(2, 'a'), (5, 'b'), (5, 'c'), (8, 'd')],
        ),
        (
            (5, 'z'),
            OnEqual::Replace,
            Inserted::Replaced((5, 'b')),
            &[(2, 'a'), (5, 'z'), (5, 'c'), (8, 'd')],
        ),
        (
            (8, 'z'),
            OnEqual::Replace,
            Inserted::Replaced((8, 'd')),
            &[(2, 'a'), (5, 'b'), (5, 'c'), (8, 'z')],
        ),
        (
            (5, 'z'),
            OnEqual::After,
            Inserted::Added,
            &[(2, 'a'), (5, 'b'), (5, 'c'), (5, 'z'), (8, 'd')],
        ),
    ];
    for (item, on_equal, inserted, after) in cases {
        let mut items = sorted(start);
        assert_eq!(
            items.insert(item, on_equal),
            inserted,
            "{item:?} {on_equal:?}"
        );
        assert_eq!(*items, *after, "{item:?} {on_equal:?}");
    }
    let mut empty = SortedVec::<Entry, ByFirst>::new();
    assert_eq!(empty.insert((5, 'a'), OnEqual::Keep), Inserted::Added);
    assert_eq!(*empty, [(5, 'a')]);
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
        (
            &[(5, 'a'), (1, 'b'), (3, 'c')],
            &[(1, 'b'), (3, 'c'), (5, 'a')],
        ),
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
