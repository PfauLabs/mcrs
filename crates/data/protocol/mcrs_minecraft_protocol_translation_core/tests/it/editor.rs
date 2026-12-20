use mcrs_minecraft_protocol::RawBytes;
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
fn holder_set_rejects_a_negative_listed_count() {
    let remap = Remap::new(
        Schema::native(),
        Schema::of(777).unwrap(),
        Domain::Registry(Registry::named("minecraft:item").unwrap()),
    )
    .unwrap();
    let mut edits = Edits::default();
    let mut editor = Editor::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], &mut edits);
    assert_eq!(
        editor.holder_set(&remap),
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
fn finish_applies_absorption_and_boundaries() {
    let cases: [(&str, Rule, Result<Vec<u8>, TranslateError>); 4] = [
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
    ];
    check(cases);
}

#[test]
fn finish_orders_inserts_and_rejects_conflicts() {
    let cases: [(&str, Rule, Result<Vec<u8>, TranslateError>); 5] = [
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
    check(cases);
}

fn check(cases: impl IntoIterator<Item = (&'static str, Rule, Result<Vec<u8>, TranslateError>)>) {
    for (name, rule, expected) in cases {
        assert_eq!(edited(&BODY, rule), expected, "{name}");
    }
}

fn entry<'a>(e: &mut Editor<'a, '_>, value: usize) -> Result<Part<'a, ()>, TranslateError> {
    let at = e.rest();
    let id = take(e, 1)?;
    e.replace(&id, &raw(&[0x77]))?;
    if value > 1 {
        e.bytes(1)?;
        let inner = take(e, 1)?;
        e.replace(&inner, &raw(&[0xEE]))?;
        e.bytes(value - 2)?;
    } else {
        e.bytes(value)?;
    }
    e.between(at, e.rest())
}

fn drop_entry(e: &mut Editor<'_, '_>, value: usize, written: &[u8]) -> Result<(), TranslateError> {
    let field = entry(e, value)?;
    let collapsed = e.collapse(&field)?;
    assert_eq!(collapsed.output(), written);
    let field = collapsed.field();
    e.remove(&field)
}

#[test]
fn a_removal_absorbs_a_collapsed_entry() {
    let cases: [(&str, Rule, Result<Vec<u8>, TranslateError>); 6] = [
        (
            "a removal absorbs the type id and the inner edits of a collapsed entry",
            |e| {
                e.bytes(2)?;
                drop_entry(e, 3, &[0x77, 3, 0xEE, 5])
            },
            Ok(vec![0, 1, 6, 7, 8, 9]),
        ),
        (
            "a removal absorbs the type id of an entry with an empty value",
            |e| {
                e.bytes(2)?;
                drop_entry(e, 0, &[0x77])
            },
            Ok(vec![0, 1, 3, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "a kept collapse writes the output of its entry",
            |e| {
                e.bytes(2)?;
                let field = entry(e, 3)?;
                let collapsed = e.collapse(&field)?;
                assert_eq!(collapsed.output(), [0x77, 3, 0xEE, 5]);
                let tail = take(e, 1)?;
                e.replace(&tail, &raw(&[0xAA]))
            },
            Ok(vec![0, 1, 0x77, 3, 0xEE, 5, 0xAA, 7, 8, 9]),
        ),
        (
            "a collapse with no edits inside writes the input and adds no edit",
            |e| {
                let head = take(e, 1)?;
                e.replace(&head, &raw(&[0xAA]))?;
                let field = take(e, 2)?;
                let collapsed = e.collapse(&field)?;
                assert_eq!(collapsed.output(), [1, 2]);
                let field = collapsed.field();
                e.remove(&field)
            },
            Ok(vec![0xAA, 3, 4, 5, 6, 7, 8, 9]),
        ),
        (
            "a removal in the sub-editor of a second source keeps the outer edits",
            |e| {
                let head = take(e, 1)?;
                e.replace(&head, &raw(&[0xAA]))?;
                let rest = take(e, 9)?;
                e.replace_source(&rest, &[10, 11, 12, 13, 14], |source| {
                    let empty = source.here();
                    let collapsed = source.collapse(&empty)?;
                    assert!(collapsed.output().is_empty());
                    drop_entry(source, 3, &[0x77, 11, 0xEE, 13])
                })
            },
            Ok(vec![0xAA, 14]),
        ),
        (
            "an earlier edit that overlaps the collapsed field is an internal error",
            |e| {
                let at = e.rest();
                let head = take(e, 2)?;
                e.replace(&head, &raw(&[0xAA]))?;
                e.bytes(2)?;
                let tail = take(e, 1)?;
                e.replace(&tail, &raw(&[0xBB]))?;
                let field = e.between(at.get(1..).unwrap_or_default(), e.rest())?;
                e.collapse(&field).map(drop)
            },
            Err(TranslateError::Internal),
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

fn sequential(input: &[u8], segments: &[Segment]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = input;
    for segment in segments {
        if let Some(before) = &segment.before {
            out.extend_from_slice(before);
        }
        let (field, tail) = rest.split_at_checked(segment.len).unwrap_or_default();
        rest = tail;
        match &segment.action {
            Action::Keep => out.extend_from_slice(field),
            Action::Replace(bytes) => out.extend_from_slice(bytes),
            Action::Remove => {}
        }
    }
    out.extend_from_slice(rest);
    out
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
    fn disjoint_edits_in_each_order_match_a_sequential_rewrite(
        segments in prop::collection::vec(segment(), 0..8),
        tail in 0usize..3,
        seed in any::<u64>(),
    ) {
        let len = segments.iter().map(|segment| segment.len).sum::<usize>() + tail;
        let input = (0..len).map(|index| u8::try_from(index).unwrap_or(0)).collect::<Vec<_>>();
        let expected = sequential(&input, &segments);
        prop_assert_eq!(field_edits(&input, &segments, seed), Ok(expected.clone()));
        prop_assert_eq!(field_edits(&input, &segments, seed.rotate_left(29)), Ok(expected));
    }
}
