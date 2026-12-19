use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol_translation_core::Cursor;
use mcrs_minecraft_protocol_translation_core::Domain;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Records;
use mcrs_minecraft_protocol_translation_core::Registry;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use proptest::prelude::*;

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

const BODY: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

type Rule = fn(&mut Editor<'_, '_>) -> Result<(), TranslateError>;

fn edited(
    input: &[u8],
    rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Vec<u8>, TranslateError> {
    let mut buf = Vec::new();
    Records { buf: &mut buf }.edit(&mut Edits::default(), 0, input, rule)?;
    Ok(buf.split_off(5))
}

fn raw(bytes: &'static [u8]) -> RawBytes<'static> {
    RawBytes(bytes)
}

fn take<'a>(e: &mut Editor<'a, '_>, len: usize) -> Result<Part<'a, ()>, TranslateError> {
    let at = e.rest();
    e.bytes(len)?;
    e.between(at, e.rest())
}

#[test]
fn finish_applies_absorption_boundaries_and_conflicts() {
    let cases: [(&str, Rule, Result<Vec<u8>, TranslateError>); 9] = [
        (
            "a span absorbs the edits of its sub-rule",
            |e| {
                e.bytes(2)?;
                let span = e.span(|e| {
                    e.bytes(1)?;
                    let inner = take(e, 1)?;
                    e.replace(&inner, &raw(&[0xEE]))?;
                    e.bytes(2).map(drop)
                })?;
                e.replace(&span, &raw(&[0xAA]))
            },
            Ok(vec![0, 1, 0xAA, 6, 7, 8, 9]),
        ),
        (
            "a span absorbs an edit of its sub-rule on its whole field",
            |e| {
                let span = e.span(|e| {
                    let inner = take(e, 2)?;
                    e.replace(&inner, &raw(&[0xEE]))
                })?;
                e.replace(&span, &raw(&[0xAA]))
            },
            Ok(vec![0xAA, 2, 3, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "a remove absorbs the edits strictly inside its field",
            |e| {
                let at = e.rest();
                e.bytes(2)?;
                let inner = take(e, 1)?;
                e.insert(&inner, &raw(&[0xB0]))?;
                e.bytes(1)?;
                let outer = e.between(at, e.rest())?;
                e.remove(&outer)?;
                e.replace(&inner, &raw(&[0xEE]))
            },
            Ok(vec![4, 5, 6, 7, 8, 9]),
        ),
        (
            "an insert at the start of a replaced field comes before it",
            |e| {
                let head = take(e, 2)?;
                let field = take(e, 2)?;
                e.replace(&field, &raw(&[0xAA]))?;
                e.insert(&head, &raw(&[0xB1]))?;
                e.insert(&field, &raw(&[0xB2]))
            },
            Ok(vec![0, 1, 0xB1, 0xAA, 0xB2, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "an insert at the end of a removed field comes after it",
            |e| {
                let field = take(e, 3)?;
                e.insert(&field, &raw(&[0xB2]))?;
                e.remove(&field)
            },
            Ok(vec![0xB2, 3, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "two inserts at one offset keep their order",
            |e| {
                let head = take(e, 1)?;
                e.insert(&head, &raw(&[0xB1]))?;
                let here = e.here();
                e.insert(&here, &raw(&[0xB2]))
            },
            Ok(vec![0, 0xB1, 0xB2, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "a partial overlap is an internal error",
            |e| {
                let at = e.rest();
                e.bytes(3)?;
                let left = e.between(at, e.rest())?;
                e.bytes(2)?;
                let right = e.between(at.get(2..).unwrap_or_default(), e.rest())?;
                e.replace(&left, &raw(&[0xAA]))?;
                e.remove(&right)
            },
            Err(TranslateError::Internal),
        ),
        (
            "two edits of one field are an internal error",
            |e| {
                let field = take(e, 2)?;
                e.replace(&field, &raw(&[0xAA]))?;
                e.remove(&field)
            },
            Err(TranslateError::Internal),
        ),
        (
            "a replacement can change the width of its field",
            |e| {
                e.bytes(1)?;
                let field = take(e, 1)?;
                e.replace(&field, &mcrs_minecraft_protocol::VarInt(300))
            },
            Ok(vec![0, 0xAC, 0x02, 2, 3, 4, 5, 6, 7, 8, 9]),
        ),
    ];
    for (name, rule, expected) in cases {
        assert_eq!(edited(&BODY, rule), expected, "{name}");
    }
}

#[derive(Clone, Debug)]
enum Action {
    Keep,
    Replace(Vec<u8>),
    Remove,
}

#[derive(Clone, Debug)]
struct Segment {
    len: usize,
    action: Action,
    before: Option<Vec<u8>>,
    inner: bool,
}

fn segment() -> impl Strategy<Value = Segment> {
    let action = prop_oneof![
        Just(Action::Keep),
        prop::collection::vec(any::<u8>(), 1..3).prop_map(Action::Replace),
        Just(Action::Remove),
    ];
    (
        1usize..5,
        action,
        prop::option::of(prop::collection::vec(any::<u8>(), 1..3)),
        any::<bool>(),
    )
        .prop_map(|(len, action, before, inner)| Segment {
            len,
            action,
            before,
            inner,
        })
}

fn positional(input: &[u8], segments: &[Segment]) -> Vec<u8> {
    let mut buf = Vec::new();
    let written = Records { buf: &mut buf }.rewrite(0, input, |c| {
        for segment in segments {
            if let Some(before) = &segment.before {
                c.put(before)?;
            }
            let at = c.at();
            c.bytes(segment.len)?;
            match &segment.action {
                Action::Keep => {}
                Action::Replace(bytes) => {
                    c.cut(at)?;
                    c.put(bytes)?;
                }
                Action::Remove => c.cut(at)?,
            }
        }
        Ok(())
    });
    assert_eq!(written, Ok(()));
    buf.split_off(5)
}

enum Planned<'a, 'b> {
    Replace(Part<'a, ()>, &'b [u8]),
    Remove(Part<'a, ()>),
    Insert(Part<'a, ()>, &'b [u8]),
}

fn shuffled<T>(items: &mut [T], mut seed: u64) {
    for index in (1..items.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let bound = u64::try_from(index).unwrap_or(0).saturating_add(1);
        let other = usize::try_from(seed % bound).unwrap_or(0);
        items.swap(index, other);
    }
}

fn field_edits(input: &[u8], segments: &[Segment], seed: u64) -> Result<Vec<u8>, TranslateError> {
    edited(input, |e| {
        let mut planned = Vec::new();
        let mut previous = e.here();
        for segment in segments {
            if let Some(before) = &segment.before {
                planned.push(Planned::Insert(previous, before.as_slice()));
            }
            let at = e.rest();
            let field = take(e, segment.len)?;
            let absorbing = !matches!(segment.action, Action::Keep);
            if absorbing && segment.inner && segment.len >= 3 {
                let inner = e.between(
                    at.get(1..).unwrap_or_default(),
                    at.get(2..).unwrap_or_default(),
                )?;
                planned.push(Planned::Replace(inner, &[0xEE, 0xEE]));
                planned.push(Planned::Insert(inner, &[0xEF]));
            }
            match &segment.action {
                Action::Keep => {}
                Action::Replace(bytes) => planned.push(Planned::Replace(field, bytes.as_slice())),
                Action::Remove => planned.push(Planned::Remove(field)),
            }
            previous = field;
        }
        shuffled(&mut planned, seed | 1);
        for edit in &planned {
            match edit {
                Planned::Replace(field, bytes) => e.replace(field, &RawBytes(bytes))?,
                Planned::Remove(field) => e.remove(field)?,
                Planned::Insert(after, bytes) => e.insert(after, &RawBytes(bytes))?,
            }
        }
        Ok(())
    })
}

proptest! {
    #[test]
    fn disjoint_edits_in_each_order_match_the_positional_cursor(
        segments in prop::collection::vec(segment(), 0..8),
        tail in 0usize..3,
        seed in any::<u64>(),
    ) {
        let len = segments.iter().map(|segment| segment.len).sum::<usize>() + tail;
        let input = (0..len).map(|index| u8::try_from(index).unwrap_or(0)).collect::<Vec<_>>();
        let expected = positional(&input, &segments);
        prop_assert_eq!(field_edits(&input, &segments, seed), Ok(expected.clone()));
        prop_assert_eq!(field_edits(&input, &segments, seed.rotate_left(29)), Ok(expected));
    }
}
