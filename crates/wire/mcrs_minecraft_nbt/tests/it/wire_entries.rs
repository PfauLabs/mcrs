use mcrs_minecraft_nbt::{
    COMPOUND_ID, END_ID, INT_ID, LIST_ID, STRING_ID, WireEntries, WireEntry, split_wire_payload,
};

#[test]
fn entries_lend_name_tag_and_payload_spans() {
    let compound = [
        &[STRING_ID, 0, 1, b'a', 0, 2, b'h', b'i'][..],
        &[INT_ID, 0, 1, b'b', 0, 0, 0, 7],
        &[LIST_ID, 0, 1, b'c', INT_ID, 0, 0, 0, 1, 0, 0, 0, 9],
        &[END_ID, 0xAB],
    ]
    .concat();
    let entries: Vec<_> = WireEntries::new(&compound)
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        entries,
        [
            WireEntry {
                name: b"a",
                tag_id: STRING_ID,
                payload: &[0, 2, b'h', b'i'],
            },
            WireEntry {
                name: b"b",
                tag_id: INT_ID,
                payload: &[0, 0, 0, 7],
            },
            WireEntry {
                name: b"c",
                tag_id: LIST_ID,
                payload: &[INT_ID, 0, 0, 0, 1, 0, 0, 0, 9],
            },
        ]
    );
}

#[test]
fn a_truncated_entry_ends_the_iteration_with_one_error() {
    let compound = [INT_ID, 0, 1, b'b', 0, 0];
    let mut entries = WireEntries::new(&compound);
    assert!(entries.next().is_some_and(|entry| entry.is_err()));
    assert!(entries.next().is_none());
}

#[test]
fn a_payload_split_advances_past_the_payload() {
    let input = [COMPOUND_ID, END_ID, 0xAB];
    let mut rest = &input[1..];
    assert_eq!(
        split_wire_payload(&mut rest, COMPOUND_ID, 0).ok(),
        Some(&[END_ID][..])
    );
    assert_eq!(rest, [0xAB]);
}
