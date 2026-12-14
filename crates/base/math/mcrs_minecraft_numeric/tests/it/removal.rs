use mcrs_minecraft_numeric::{swap_remove_first, try_remove};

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
