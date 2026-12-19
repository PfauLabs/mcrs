use mcrs_minecraft_protocol_translation_core::Cursor;
use mcrs_minecraft_protocol_translation_core::Domain;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Registry;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_core::TranslateError;

#[test]
fn reads_stay_pending_until_a_write_and_a_cut_drops_them() {
    let input = [2, b'h', b'i', 5, 7, 8, 9, 9];
    let mut out = vec![0xFF];
    let mut cursor = Cursor::new(&input, &mut out);
    assert_eq!(cursor.string(), Ok(&b"hi"[..]));
    let dropped = cursor.at();
    assert_eq!(cursor.var_int(), Ok(5));
    assert_eq!(cursor.var_int(), Ok(7));
    assert_eq!(cursor.cut(dropped), Ok(()));
    assert_eq!(cursor.put(&[1, 2]), Ok(()));
    assert_eq!(cursor.array::<1>(), Ok([8]));
    let mut second = cursor.source(&[4, 6]);
    assert_eq!(second.var_int(), Ok(4));
    second.mark();
    assert_eq!(cursor.rest(), &[9, 9]);
    let rest = cursor.rest();
    assert_eq!(cursor.put(rest), Ok(()));
    assert_eq!(out, [0xFF, 2, b'h', b'i', 1, 2, 8, 4, 9, 9]);
}

#[test]
fn insert_moves_the_bytes_after_from_to_at() {
    let mut out = vec![1];
    let mut cursor = Cursor::new(&[7, 8], &mut out);
    let at = cursor.mark();
    assert_eq!(cursor.put(&[2, 3]), Ok(()));
    let from = cursor.mark();
    assert_eq!(cursor.array::<2>(), Ok([7, 8]));
    assert_eq!(cursor.insert(at, from), Ok(()));
    let end = cursor.mark();
    assert_eq!(cursor.insert(end, end), Ok(()));
    assert_eq!(out, [1, 7, 8, 2, 3]);
}

#[test]
fn set_var_int_replaces_the_var_int_at_the_mark_in_its_new_width() {
    let cases: [(&[u8], u32, &[u8]); 4] = [
        (&[5], 300, &[1, 0xAC, 0x02, 10, 11]),
        (&[0xAC, 0x02], 5, &[1, 5, 10, 11]),
        (&[5], 6, &[1, 6, 10, 11]),
        (&[5], 5, &[1, 5, 10, 11]),
    ];
    for (count, value, expected) in cases {
        let input = [count, &[10, 11]].concat();
        let mut out = vec![1];
        let mut cursor = Cursor::new(&input, &mut out);
        let mark = cursor.mark();
        cursor.var_int().unwrap();
        assert_eq!(cursor.array::<2>(), Ok([10, 11]));
        assert_eq!(cursor.set_var_int(mark, value), Ok(()));
        assert_eq!(out, expected);
    }
}

#[test]
fn a_position_outside_the_output_is_an_internal_error() {
    let mut long = Vec::new();
    let mut other = Cursor::new(&[], &mut long);
    other.put(&[1, 2, 3, 4]).unwrap();
    let beyond = other.mark();
    let mut out = vec![1, 2];
    let mut cursor = Cursor::new(&[], &mut out);
    let start = cursor.mark();
    assert_eq!(cursor.insert(beyond, start), Err(TranslateError::Internal));
    assert_eq!(cursor.insert(start, beyond), Err(TranslateError::Internal));
    assert_eq!(cursor.set_var_int(beyond, 1), Err(TranslateError::Internal));
    assert_eq!(
        cursor.set_var_int(start, u32::MAX),
        Err(TranslateError::Internal)
    );
}

#[test]
fn written_since_includes_the_pending_reads() {
    let mut out = vec![1];
    let mut cursor = Cursor::new(&[7, 8, 9], &mut out);
    let start = cursor.mark();
    assert_eq!(cursor.array::<2>(), Ok([7, 8]));
    assert_eq!(cursor.written_since(start), &[7, 8]);
}

#[test]
fn remove_marker_drops_the_zero_after_the_var_int_at_the_mark() {
    let cases: [(&[u8], Result<(), TranslateError>, &[u8]); 3] = [
        (&[0xAC, 0x02, 0, 5], Ok(()), &[1, 0xAC, 0x02, 5]),
        (&[3, 1, 5], Err(TranslateError::Internal), &[1, 3, 1, 5]),
        (&[3], Err(TranslateError::Internal), &[1, 3]),
    ];
    for (input, result, expected) in cases {
        let mut out = vec![1];
        let mut cursor = Cursor::new(input, &mut out);
        let count = cursor.mark();
        assert_eq!(cursor.bytes(input.len()).map(<[u8]>::len), Ok(input.len()));
        assert_eq!(cursor.remove_marker(count), result);
        assert_eq!(out, expected);
    }
}

#[test]
fn holder_set_rejects_a_negative_listed_count() {
    let remap = Remap::new(
        Schema::native(),
        Schema::of(777).unwrap(),
        Domain::Registry(Registry::named("minecraft:item").unwrap()),
    )
    .unwrap();
    let mut out = Vec::new();
    let mut cursor = Cursor::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], &mut out);
    assert_eq!(
        cursor.holder_set(&remap),
        Err(TranslateError::Malformed(Malformed::Body))
    );
}
