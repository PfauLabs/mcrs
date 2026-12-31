use std::fmt;

use mcrs_test_alloc::largest_request;
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny, SeqAccess, Visitor};

use crate::support::{
    AnyTag, Failure, Fault, LongArray, Seen, counted, from_file, read_tag_unbounded, tag,
};

const A_MEGABYTE: usize = 1 << 20;
const A_HANDFUL_OF_CALLS: usize = 64;

const END: u8 = 0;
const BYTE: u8 = 1;
const SHORT: u8 = 2;
const INT: u8 = 3;
const LONG: u8 = 4;
const FLOAT: u8 = 5;
const DOUBLE: u8 = 6;
const BYTE_ARRAY: u8 = 7;
const LIST: u8 = 9;
const COMPOUND: u8 = 10;
const INT_ARRAY: u8 = 11;
const LONG_ARRAY: u8 = 12;

const FIXED_SIZE: [(u8, usize); 6] = [
    (BYTE, 1),
    (SHORT, 2),
    (INT, 4),
    (LONG, 8),
    (FLOAT, 4),
    (DOUBLE, 8),
];

fn array_of(declared: i32, present: &[u8]) -> Vec<u8> {
    [&declared.to_be_bytes()[..], present].concat()
}

fn list_of(element: u8, declared: i32, present: &[u8]) -> Vec<u8> {
    [&[element][..], &array_of(declared, present)].concat()
}

fn truncated(kind: u8, declared: i32, present: &[u8]) -> Vec<u8> {
    if kind == LIST {
        list_of(LONG, declared, present)
    } else {
        array_of(declared, present)
    }
}

fn root(fields: &[(u8, &str, &[u8])]) -> Vec<u8> {
    let mut bytes = vec![COMPOUND, 0, 0];
    for (kind, name, payload) in fields {
        bytes.push(*kind);
        bytes.extend_from_slice(&(name.len() as u16).to_be_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(payload);
    }
    bytes.push(END);
    bytes
}

fn unclosed(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = root(&[(kind, "data", payload)]);
    bytes.pop();
    bytes
}

struct Whole;

impl<'de> Deserialize<'de> for Whole {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bytes;

        impl<'de> Visitor<'de> for Bytes {
            type Value = Whole;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an array")
            }

            fn visit_bytes<E>(self, _: &[u8]) -> Result<Whole, E> {
                Ok(Whole)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Whole, A::Error> {
                let mut words = Vec::<i64>::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(word) = seq.next_element()? {
                    words.push(word);
                }
                Ok(Whole)
            }
        }

        deserializer.deserialize_bytes(Bytes)
    }
}

#[derive(Deserialize)]
struct Holder<T> {
    data: T,
}

fn fault<T>(read: Result<T, Failure>) -> Option<Fault> {
    read.err().map(|error| error.fault)
}

#[test]
fn a_typed_read_of_a_declared_length_past_the_input_is_an_error_and_not_an_allocation() {
    for kind in [BYTE_ARRAY, INT_ARRAY, LONG_ARRAY, LIST] {
        for declared in [100_000_000, i32::MAX] {
            let bytes = unclosed(kind, &truncated(kind, declared, &[7; 16]));
            assert!(bytes.len() < 200);

            let (read, largest) = largest_request(|| from_file::<Holder<Whole>>(&bytes));
            assert_eq!(fault(read), Some(Fault::Truncated), "{kind}: {declared}");
            assert!(
                largest < A_MEGABYTE,
                "{kind}: {declared} asked for {largest}"
            );
        }
    }
}

#[test]
fn a_tree_read_of_a_declared_length_past_the_input_is_an_error_and_not_an_allocation() {
    let mut inputs: Vec<Vec<u8>> = [BYTE_ARRAY, INT_ARRAY, LONG_ARRAY, LIST]
        .map(|kind| [&[kind][..], &truncated(kind, i32::MAX, &[7; 16])].concat())
        .into();
    inputs.push([&[LIST][..], &list_of(COMPOUND, i32::MAX, &[])].concat());
    inputs.push(vec![COMPOUND]);
    for bytes in inputs {
        let (read, largest) = largest_request(|| read_tag_unbounded(&bytes));
        assert_eq!(fault(read), Some(Fault::Truncated), "{bytes:02x?}");
        assert!(largest < A_MEGABYTE, "{bytes:02x?} asked for {largest}");
    }
}

#[test]
fn an_array_longer_than_one_read_step_comes_back_whole() {
    #[derive(Deserialize)]
    struct Read {
        data: LongArray,
    }

    let words: Vec<i64> = (0..100_000).map(|i| i * 0x0101_0101 - 7).collect();
    let payload: Vec<u8> = words.iter().copied().flat_map(i64::to_be_bytes).collect();

    let field = array_of(words.len() as i32, &payload);
    let holder: Read = from_file(&root(&[(LONG_ARRAY, "data", &field)])).unwrap();
    assert_eq!(holder.data.0, words);
    let holder: Holder<Seen> = from_file(&root(&[(LONG_ARRAY, "data", &field)])).unwrap();
    assert_eq!(holder.data, Seen::Array("long", payload.clone()));

    let bytes = [&[LONG_ARRAY][..], &field].concat();
    let read = read_tag_unbounded(&bytes).unwrap();
    let mut back = Vec::new();
    assert!(crate::support::encode_into(&read, &mut back));
    assert_eq!(back, bytes);
}

#[derive(Deserialize, Debug)]
struct Kept {
    kept: i32,
}

#[derive(Deserialize, Debug)]
struct Elements {
    #[serde(rename = "data")]
    _data: Vec<IgnoredAny>,
}

fn refused_fault<T: DeserializeOwned>(bytes: &[u8]) -> Option<Fault> {
    fault(counted::<T>(bytes).0)
}

#[test]
fn a_list_of_end_tags_with_a_length_is_refused_on_every_path_that_meets_one() {
    let end_list = list_of(END, i32::MAX, &[]);
    let seven = 7i32.to_be_bytes();

    let skipped = root(&[(LIST, "skipped", &end_list), (INT, "kept", &seven)]);
    assert!(skipped.len() < 40);
    assert_eq!(refused_fault::<Kept>(&skipped), Some(Fault::EndList));

    let eight = list_of(LIST, 8, &end_list.repeat(8));
    let nested = root(&[(LIST, "skipped", &eight), (INT, "kept", &seven)]);
    assert!(nested.len() < 80);
    assert_eq!(refused_fault::<Kept>(&nested), Some(Fault::EndList));

    let data = root(&[(LIST, "data", &end_list)]);
    assert_eq!(refused_fault::<Elements>(&data), Some(Fault::EndList));

    let wrapper = [&[LIST, 0, 0][..], &end_list, &[END]].concat();
    let wrapped = root(&[(LIST, "data", &list_of(COMPOUND, 1, &wrapper))]);
    assert_eq!(refused_fault::<Elements>(&wrapped), Some(Fault::EndList));

    let alone = [&[LIST][..], &end_list].concat();
    let (read, largest) = largest_request(|| read_tag_unbounded(&alone));
    assert_eq!(fault(read), Some(Fault::EndList));
    assert!(largest < A_MEGABYTE, "asked for {largest} bytes at once");
}

#[test]
fn an_empty_list_of_end_tags_is_an_empty_list() {
    let empty = list_of(END, 0, &[]);
    let seven = 7i32.to_be_bytes();

    let skipped = root(&[(LIST, "skipped", &empty), (INT, "kept", &seven)]);
    assert_eq!(counted::<Kept>(&skipped).0.unwrap().kept, 7);

    let read = from_file::<Holder<Vec<i32>>>(&root(&[(LIST, "data", &empty)]));
    assert!(read.unwrap().data.is_empty());

    assert_eq!(
        read_tag_unbounded(&[LIST, END, 0, 0, 0, 0]),
        Ok::<AnyTag, _>(tag("090000000000"))
    );
}

#[test]
fn a_skipped_list_of_fixed_size_elements_is_passed_in_one_step() {
    let seven = 7i32.to_be_bytes();
    for (element, size) in FIXED_SIZE {
        let list = list_of(element, 100_000, &vec![0x5a; 100_000 * size]);
        let bytes = root(&[(LIST, "skipped", &list), (INT, "kept", &seven)]);

        let (read, calls) = counted::<Kept>(&bytes);
        assert_eq!(read.unwrap().kept, 7, "element {element}");
        assert!(
            calls < A_HANDFUL_OF_CALLS,
            "element {element}: {calls} calls"
        );
    }
}

#[test]
fn a_list_declaring_more_than_the_input_holds_stops_at_the_first_missing_element() {
    let elements = FIXED_SIZE.map(|(element, _)| element);
    for element in elements.into_iter().chain([COMPOUND]) {
        let bytes = unclosed(LIST, &list_of(element, i32::MAX, &[]));
        assert!(bytes.len() < 20);

        let (read, calls) = counted::<Kept>(&bytes);
        assert_eq!(fault(read), Some(Fault::Truncated), "skipped {element}");
        assert!(calls < A_HANDFUL_OF_CALLS, "skipped {element}: {calls}");

        let (read, calls) = counted::<Elements>(&bytes);
        assert_eq!(fault(read), Some(Fault::Truncated), "kept {element}");
        assert!(calls < A_HANDFUL_OF_CALLS, "kept {element}: {calls}");
    }
}

#[test]
fn an_array_read_goes_to_the_input_once_per_step_and_not_once_per_element() {
    for (kind, width) in [(BYTE_ARRAY, 1), (INT_ARRAY, 4), (LONG_ARRAY, 8)] {
        let payload = vec![0x5a; 100_000 * width];
        let field = array_of(100_000, &payload);

        let (read, calls) = counted::<Holder<Seen>>(&root(&[(kind, "data", &field)]));
        assert!(matches!(read.unwrap().data, Seen::Array(_, read) if read == payload));
        assert!(calls < A_HANDFUL_OF_CALLS, "{kind}: {calls} calls");
    }
}
