use super::*;

fn bits_of(bits: u32) -> Bits {
    Bits::new(bits).unwrap()
}

struct Section16;

impl SectionKind for Section16 {
    const AXIS_BITS: u32 = 4;
    const MIN_INDIRECT_BITS: u32 = 4;
}

#[test]
fn packing_and_unpacking_are_inverses() {
    for bits in 1..=16u32 {
        let cells: Vec<u16> = (0..Section16::ENTRY_COUNT)
            .map(|i| (i as u16).wrapping_mul(2654) & ((1u32 << bits) - 1) as u16)
            .collect();
        let packed = PackedArray::pack_from(bits_of(bits), &cells, |&c| u32::from(c));
        assert_eq!(
            packed.len(),
            PackedArray::packed_len(bits_of(bits), cells.len())
        );

        let mut out = vec![0u16; Section16::ENTRY_COUNT];
        PackedArray::new(bits_of(bits), &packed, cells.len())
            .unwrap()
            .unpack_into(&mut out)
            .unwrap();
        assert_eq!(out, cells, "{bits} bits");
    }
}

#[test]
fn a_data_array_of_the_wrong_length_is_an_error() {
    let short = DataLength {
        found: 3,
        expected: 4,
    };
    assert_eq!(
        PackedArray::new(bits_of(4), &[0i64; 3], 64).err(),
        Some(short)
    );

    let mut out = [0u16; 64];
    let fits_48 = PackedArray::new(bits_of(4), &[0i64; 3], 48).unwrap();
    assert_eq!(fits_48.unpack_into(&mut out), Err(short));
}

#[test]
fn remapping_translates_every_cell_through_the_table() {
    let cells: Vec<u16> = (0..64u16).map(|i| i % 4).collect();
    let packed = PackedArray::pack_from(bits_of(2), &cells, |&c| u32::from(c));
    let table = [70u16, 71, 72, 73];
    let mut out = [0u16; 64];
    PackedArray::new(bits_of(2), &packed, 64)
        .unwrap()
        .remap_into(&table, &mut out)
        .unwrap();
    assert!(
        out.iter()
            .zip(&cells)
            .all(|(&o, &c)| o == table[c as usize])
    );
}

#[test]
fn the_word_wise_bound_test_matches_a_cell_by_cell_scan() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for bits in 1..=16u32 {
        let width = 1u32 << bits;
        for entry_count in [1usize, 2, 63, 64, 65, 100, 4096] {
            let cells: Vec<u16> = (0..entry_count)
                .map(|_| (next() % u64::from(width)) as u16)
                .collect();
            let packed = PackedArray::pack_from(bits_of(bits), &cells, |&c| u32::from(c));
            for limit in [1usize, 2, 3, (width / 2) as usize, width as usize] {
                let naive = cells.iter().any(|&c| c as usize >= limit);
                let array = PackedArray::new(bits_of(bits), &packed, entry_count).unwrap();
                assert_eq!(
                    array.any_entry_past(limit),
                    naive,
                    "{bits} bits, {entry_count} entries, limit {limit}"
                );
                assert_eq!(
                    array.first_entry_past(limit).is_some(),
                    naive,
                    "{bits} bits, {entry_count} entries, limit {limit}"
                );
            }
        }
    }
}

#[test]
fn padding_past_the_last_cell_is_not_an_entry() {
    let entry_count = 10;
    let mut packed =
        PackedArray::pack_from(bits_of(3), &vec![1u16; entry_count], |&c| u32::from(c));
    let last = packed.len() - 1;
    packed[last] |= 0b111 << (3 * (entry_count % bits_of(3).entries_per_long().get()));
    let array = PackedArray::new(bits_of(3), &packed, entry_count).unwrap();
    assert!(!array.any_entry_past(2));
    assert_eq!(array.first_entry_past(2), None);
}

#[test]
fn first_entry_past_finds_the_earliest_offender() {
    let mut cells = vec![0u16; 64];
    cells[9] = 5;
    cells[40] = 6;
    let packed = PackedArray::pack_from(bits_of(4), &cells, |&c| u32::from(c));
    let array = PackedArray::new(bits_of(4), &packed, 64).unwrap();
    assert_eq!(array.first_entry_past(2), Some(5));
    assert_eq!(array.first_entry_past(7), None);
}

#[test]
fn a_single_out_of_range_entry_is_found_wherever_it_sits() {
    for bits in 1..=16u32 {
        let limit = 1usize << (bits - 1);
        let per_long = bits_of(bits).entries_per_long().get();
        let entry_count = 3 * per_long + 5;
        for position in 0..entry_count {
            let mut cells = vec![0u16; entry_count];
            cells[position] = limit as u16;
            let packed = PackedArray::pack_from(bits_of(bits), &cells, |&c| u32::from(c));
            let array = PackedArray::new(bits_of(bits), &packed, entry_count).unwrap();
            assert!(array.any_entry_past(limit), "{bits} bits, cell {position}");
            assert_eq!(
                array.first_entry_past(limit),
                Some(limit as u16),
                "{bits} bits, cell {position}"
            );
            assert!(
                !array.any_entry_past(limit + 1),
                "{bits} bits, cell {position}"
            );
        }
    }
}

#[test]
fn splitting_a_homogeneous_cube_matches_a_full_scan() {
    type C = PalettedContainer<u16, 16>;
    const V: usize = C::VOLUME;

    let reference = |cells: &[u16]| {
        let c = C::from_cells(cells).unwrap();
        match c {
            PalettedContainer::Homogeneous(v) => (vec![v], vec![V as u16]),
            PalettedContainer::Heterogeneous(d) => (
                d.entries().iter().map(|e| e.value).collect::<Vec<_>>(),
                d.entries()
                    .iter()
                    .map(|e| e.count.get())
                    .collect::<Vec<_>>(),
            ),
        }
    };
    let actual = |c: &C| match c {
        PalettedContainer::Homogeneous(v) => (vec![*v], vec![V as u16]),
        PalettedContainer::Heterogeneous(d) => (
            d.entries().iter().map(|e| e.value).collect::<Vec<_>>(),
            d.entries()
                .iter()
                .map(|e| e.count.get())
                .collect::<Vec<_>>(),
        ),
    };

    for &(x, y, z) in &[
        (0usize, 0usize, 0usize),
        (1, 0, 0),
        (0, 1, 0),
        (5, 9, 13),
        (15, 15, 15),
    ] {
        let mut cells = vec![7u16; V];
        cells[y * 256 + z * 16 + x] = 42;
        let mut c = C::Homogeneous(7);
        c.set(x, y, z, 42);
        assert_eq!(actual(&c), reference(&cells), "set at {x},{y},{z}");
    }

    for &(x0, x1, y0, y1, z0, z1) in &[
        (0usize, 4usize, 0usize, 4usize, 0usize, 4usize),
        (2, 16, 3, 9, 0, 16),
        (0, 16, 0, 16, 0, 16),
    ] {
        let mut cells = vec![7u16; V];
        for y in y0..y1 {
            for z in z0..z1 {
                for x in x0..x1 {
                    cells[y * 256 + z * 16 + x] = 42;
                }
            }
        }
        let mut c = C::Homogeneous(7);
        c.fill_box(x0, x1, y0, y1, z0, z1, 42);
        assert_eq!(actual(&c), reference(&cells), "fill_box {x0}..{x1}");
    }
}

#[test]
fn mapping_two_values_onto_one_merges_their_palette_entries() {
    let cells: Vec<u16> = (0..16 * 16 * 16).map(|i| (i % 3) as u16).collect();
    let mut mapped = PalettedContainer::<u16, 16>::from_cells(&cells)
        .unwrap()
        .map(|v| v.min(1));

    let PalettedContainer::Heterogeneous(data) = &mapped else {
        panic!("two values remain");
    };
    let mut entries: Vec<(u16, u16)> = data
        .entries()
        .iter()
        .map(|entry| (entry.value, entry.count.get()))
        .collect();
    entries.sort_unstable();
    assert_eq!(entries, [(0, 1366), (1, 2730)]);

    for index in 0..16 * 16 * 16 {
        let (x, y, z) = (index & 15, index >> 8, (index >> 4) & 15);
        mapped.set(x, y, z, 0);
    }
    assert_eq!(mapped, PalettedContainer::Homogeneous(0));
}

#[test]
fn releasing_an_inner_palette_entry_keeps_the_packed_indices_on_their_values() {
    type C = PalettedContainer<u16, 16>;
    let mut cells: Vec<u16> = (0..C::VOLUME).map(|i| (i % 3) as u16).collect();
    let mut container = C::from_cells(&cells).unwrap();
    for (index, cell) in cells.iter_mut().enumerate() {
        if *cell == 0 {
            *cell = 2;
            container.set(index & 15, index >> 8, (index >> 4) & 15, 2);
        }
    }

    let PalettedContainer::Heterogeneous(data) = &container else {
        panic!("two values remain");
    };
    let table: Vec<u16> = data.entries().iter().map(|entry| entry.value).collect();
    let bits = bits_of(4);
    let words = data.packed_indices(bits);
    let mut decoded = vec![0u16; C::VOLUME];
    PackedArray::new(bits, &words, C::VOLUME)
        .unwrap()
        .remap_into(&table, &mut decoded)
        .unwrap();
    assert_eq!(decoded, cells);
    for entry in data.entries() {
        let expected = cells.iter().filter(|&&cell| cell == entry.value).count();
        assert_eq!(usize::from(entry.count.get()), expected);
    }
}
