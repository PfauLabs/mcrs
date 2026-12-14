use mcrs_minecraft_numeric::{pop_max_by_key, swap_remove_first, try_remove, try_swap_remove};

#[test]
fn try_remove_keeps_order_and_rejects_an_index_past_the_end() {
    let cases: [(&[u8], usize, Option<u8>, &[u8]); 6] = [
        (&[], 0, None, &[]),
        (&[1, 2, 3], 3, None, &[1, 2, 3]),
        (&[1, 2, 3], usize::MAX, None, &[1, 2, 3]),
        (&[1, 2, 3], 0, Some(1), &[2, 3]),
        (&[1, 2, 3], 1, Some(2), &[1, 3]),
        (&[1, 2, 3], 2, Some(3), &[1, 2]),
    ];
    for (start, index, removed, after) in cases {
        let mut items = start.to_vec();
        assert_eq!(
            try_remove(&mut items, index),
            removed,
            "{start:?} at {index}"
        );
        assert_eq!(items, after, "{start:?} at {index}");
    }
}

#[test]
fn try_swap_remove_moves_the_last_item_into_the_hole() {
    let cases: [(&[u8], usize, Option<u8>, &[u8]); 6] = [
        (&[], 0, None, &[]),
        (&[1, 2, 3], 3, None, &[1, 2, 3]),
        (&[1, 2, 3], 4, None, &[1, 2, 3]),
        (&[1, 2, 3], 0, Some(1), &[3, 2]),
        (&[1, 2, 3], 2, Some(3), &[1, 2]),
        (&[7], 0, Some(7), &[]),
    ];
    for (start, index, removed, after) in cases {
        let mut items = start.to_vec();
        let capacity = items.capacity();
        assert_eq!(
            try_swap_remove(&mut items, index),
            removed,
            "{start:?} at {index}"
        );
        assert_eq!(items, after, "{start:?} at {index}");
        assert_eq!(items.capacity(), capacity, "{start:?} at {index}");
    }
}

#[test]
fn swap_remove_first_takes_the_earliest_match() {
    let cases: [(&[u8], u8, Option<u8>, &[u8]); 5] = [
        (&[], 1, None, &[]),
        (&[1, 2, 3], 9, None, &[1, 2, 3]),
        (&[1, 2, 3], 3, Some(3), &[1, 2]),
        (&[4, 2, 4, 5], 4, Some(4), &[5, 2, 4]),
        (&[1, 2, 3], 2, Some(2), &[1, 3]),
    ];
    for (start, wanted, removed, after) in cases {
        let mut items = start.to_vec();
        assert_eq!(
            swap_remove_first(&mut items, |item| *item == wanted),
            removed,
            "{start:?} for {wanted}"
        );
        assert_eq!(items, after, "{start:?} for {wanted}");
    }
}

#[test]
fn pop_max_by_key_takes_the_last_of_equal_maxima() {
    let cases: [(&[(u8, char)], Option<(u8, char)>); 5] = [
        (&[], None),
        (&[(1, 'a')], Some((1, 'a'))),
        (&[(9, 'a'), (1, 'b'), (3, 'c')], Some((9, 'a'))),
        (&[(9, 'a'), (1, 'b'), (9, 'c')], Some((9, 'c'))),
        (&[(9, 'a'), (9, 'b'), (1, 'c')], Some((9, 'b'))),
    ];
    for (start, popped) in cases {
        let mut items = start.to_vec();
        assert_eq!(
            pop_max_by_key(&mut items, |item| item.0),
            popped,
            "{start:?}"
        );
        let mut rest = items.clone();
        rest.extend(popped);
        rest.sort_unstable();
        let mut all = start.to_vec();
        all.sort_unstable();
        assert_eq!(rest, all, "{start:?} keeps every other item");
    }
}
