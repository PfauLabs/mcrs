use core::num::NonZeroUsize;

use mcrs_minecraft_numeric::{exact_chunks, exact_chunks_mut};

#[test]
fn exact_chunks_yield_full_chunks_and_keep_the_tail_as_remainder() {
    let cases: [(&[u8], usize, &[&[u8]], &[u8]); 5] = [
        (&[], 2, &[], &[]),
        (&[1, 2], 3, &[], &[1, 2]),
        (&[1, 2, 3, 4], 2, &[&[1, 2], &[3, 4]], &[]),
        (&[1, 2, 3, 4, 5], 2, &[&[1, 2], &[3, 4]], &[5]),
        (&[1, 2, 3], 1, &[&[1], &[2], &[3]], &[]),
    ];
    for (input, len, chunks, remainder) in cases {
        let len = NonZeroUsize::new(len).unwrap();
        let mut iter = exact_chunks(input, len);
        assert_eq!(
            iter.size_hint(),
            (chunks.len(), Some(chunks.len())),
            "{input:?}"
        );
        assert_eq!(iter.remainder(), remainder, "{input:?} before");
        let first = iter.next();
        assert_eq!(first, chunks.first().copied(), "{input:?}");
        assert_eq!(iter.remainder(), remainder, "{input:?} after one");
        assert_eq!(
            iter.by_ref().count() + usize::from(first.is_some()),
            chunks.len()
        );
        assert_eq!(iter.remainder(), remainder, "{input:?} after all");

        let mut owned = input.to_vec();
        let mut iter = exact_chunks_mut(&mut owned, len);
        for chunk in iter.by_ref() {
            chunk.reverse();
        }
        assert_eq!(iter.into_remainder(), remainder, "{input:?} mut");
        let expected: Vec<u8> = chunks
            .iter()
            .flat_map(|chunk| chunk.iter().rev().copied())
            .chain(remainder.iter().copied())
            .collect();
        assert_eq!(owned, expected, "{input:?} mut");
    }
}
