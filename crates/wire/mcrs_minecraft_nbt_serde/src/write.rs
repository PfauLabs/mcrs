use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::{Budget, EncodedTag, Error, Kind};
use mcrs_minecraft_wire::Sink;
use serde::Serialize;
use serde::ser::Error as _;

use crate::SerializeError;
use crate::error::tree_error;
use crate::exact_writer::{self, Head};
use crate::fast_writer::{self, SLACK};
use crate::probe::fail;
use crate::size_walk::size_of_root;

pub fn write_network<T: Serialize + ?Sized>(
    value: &T,
    out: &mut Vec<u8>,
) -> Result<(), SerializeError> {
    append(value, out, Head::Network)
}

pub fn write_file<T: Serialize + ?Sized>(
    value: &T,
    out: &mut Vec<u8>,
) -> Result<(), SerializeError> {
    append(value, out, Head::File)
}

pub fn overwrite_network<'b, T: Serialize + ?Sized>(
    value: &T,
    buffer: &'b mut Vec<u8>,
) -> Result<&'b [u8], SerializeError> {
    overwrite(value, buffer, Head::Network)
}

pub fn overwrite_file<'b, T: Serialize + ?Sized>(
    value: &T,
    buffer: &'b mut Vec<u8>,
) -> Result<&'b [u8], SerializeError> {
    overwrite(value, buffer, Head::File)
}

#[inline]
fn append<T: Serialize + ?Sized>(
    value: &T,
    out: &mut Vec<u8>,
    head: Head,
) -> Result<(), SerializeError> {
    let start = out.len();
    let Ok(size) = size_of_root(value, head) else {
        return exact_writer::append(value, out, start, head);
    };
    out.resize(start + size + SLACK, 0);
    let length = out.len();
    let end = match out.get_mut(start..) {
        Some(room) => fast_writer::write_root(value, room, head).map(|rest| length - rest.len()),
        None => fail(),
    };
    match end {
        Ok(end) => {
            out.truncate(end);
            Ok(())
        }
        Err(_) => exact_writer::append(value, out, start, head),
    }
}

#[inline]
fn overwrite<'b, T: Serialize + ?Sized>(
    value: &T,
    buffer: &'b mut Vec<u8>,
    head: Head,
) -> Result<&'b [u8], SerializeError> {
    let length = buffer.len();
    let end = match fast_writer::write_root(value, buffer, head) {
        Ok(rest) => length - rest.len(),
        Err(_) => overwrite_exact(value, buffer, head)?,
    };
    Ok(buffer.get(..end).unwrap_or_default())
}

#[cold]
#[inline(never)]
fn overwrite_exact<T: Serialize + ?Sized>(
    value: &T,
    buffer: &mut Vec<u8>,
    head: Head,
) -> Result<usize, SerializeError> {
    let end = exact_writer::overwrite(value, buffer, head)?.end;
    if buffer.len() < end + SLACK {
        buffer.resize(end + SLACK, 0);
    }
    Ok(end)
}

pub fn encode_wire<T: Serialize>(
    value: &T,
    out: &mut impl Sink,
) -> mcrs_minecraft_wire::Result<()> {
    let mut bytes = Vec::new();
    write_network(value, &mut bytes)?;
    out.put(&bytes);
    Ok(())
}

pub fn levels_of<T: Serialize + ?Sized>(
    value: &T,
    scratch: &mut Vec<u8>,
) -> Result<u32, SerializeError> {
    exact_writer::overwrite(value, scratch, Head::Network).map(|root| root.levels)
}

pub fn to_nbt_tag<T: Serialize + ?Sized>(value: &T) -> Result<NbtTag, mcrs_minecraft_nbt::Error> {
    let mut bytes = Vec::new();
    write_network(value, &mut bytes).map_err(tree_error)?;
    let Some((&id, mut payload)) = bytes.split_first() else {
        return Ok(NbtTag::End);
    };
    let Some(kind) = Kind::from_id(id) else {
        return Ok(NbtTag::End);
    };
    EncodedTag::read_payload(&mut payload, kind, 0, &mut Budget::unlimited())
        .map_err(SerializeError::custom)
        .and_then(|tag| tag.to_tag().map_err(SerializeError::custom))
        .map_err(|error: SerializeError| tree_error(error))
}

pub fn to_nbt_compound<T: Serialize + ?Sized>(
    value: &T,
) -> Result<NbtCompound, mcrs_minecraft_nbt::Error> {
    match to_nbt_tag(value)? {
        NbtTag::Compound(compound) => Ok(compound),
        other => Err(mcrs_minecraft_nbt::Error::NoRootCompound(
            other.get_type_id(),
        )),
    }
}

pub fn write_gzip_compound_tag_to_bytes(compound: &NbtCompound) -> Result<Vec<u8>, Error> {
    let mut file = Vec::new();
    compound
        .write_file(&mut file, "")
        .map_err(|error| tree_error(error.into()))?;
    gzip(&file)
}

pub fn to_gzip_bytes_vec<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    let mut file = Vec::new();
    write_file(value, &mut file).map_err(tree_error)?;
    gzip(&file)
}

fn gzip(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).map_err(Error::Incomplete)?;
    encoder.finish().map_err(Error::Incomplete)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use mcrs_minecraft_nbt::NetworkTag;
    use serde::Serializer;
    use serde::ser::{SerializeMap, SerializeSeq, SerializeStruct, SerializeTuple};

    use super::*;
    use crate::{nbt_byte_array, nbt_int_array, nbt_long_array};

    fn exact<T: Serialize>(value: &T, head: Head) -> Result<Vec<u8>, SerializeError> {
        let mut out = Vec::new();
        exact_writer::append(value, &mut out, 0, head).map(|()| out)
    }

    fn fast<T: Serialize>(value: &T, head: Head) -> Option<Vec<u8>> {
        let mut out = vec![0xAA; 1 << 17];
        let length = out.len();
        let end = length - fast_writer::write_root(value, &mut out, head).ok()?.len();
        assert!(size_of_root(value, head).is_ok());
        out.truncate(end);
        Some(out)
    }

    fn assert_equal<T: Serialize>(value: &T, buffer: &mut Vec<u8>) -> bool {
        let mut passes = true;
        for head in [Head::Network, Head::File] {
            let expected = exact(value, head);
            let fast = fast(value, head);
            passes &= fast.is_some();
            if let Some(fast) = fast {
                assert_eq!(expected, Ok(fast));
            }
            assert_eq!(overwrite(value, buffer, head).map(<[u8]>::to_vec), expected);
            let mut out = vec![0xBB; 3];
            let appended = append(value, &mut out, head);
            assert_eq!(appended.map(|()| out.split_off(3)), expected);
            assert_eq!(out, [0xBB; 3]);
        }
        passes
    }

    struct Random(u64);

    impl Random {
        fn below(&mut self, bound: u64) -> usize {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            ((mixed ^ (mixed >> 27)) % bound) as usize
        }
    }

    const KEYS: [&str; 6] = [
        "a",
        "Name",
        "a key of 21 bytes in ",
        "a key that is longer than the thirty-two held bytes of the writer",
        "caf\u{e9}",
        "",
    ];

    #[derive(Clone)]
    enum Node {
        Number(usize, i64),
        Text(String),
        Items(Vec<Node>),
        Elements(Vec<Node>),
        Tuple(Vec<Node>),
        Struct(Vec<(&'static str, Node)>),
        Map(Vec<(&'static str, Node)>),
        KeysAndValues(Vec<(&'static str, Node)>),
        Optional(Option<Box<Node>>),
        Bytes(Vec<i8>),
        Ints(Vec<i32>),
        Longs(Vec<i64>),
        Skipped,
    }

    impl Node {
        fn random(random: &mut Random, depth: u64) -> Self {
            let count = random.below(6);
            let same = random.below(8) != 0;
            let seed = random.0;
            let children = |random: &mut Random| {
                (0..count)
                    .map(|_| {
                        if same {
                            random.0 = seed;
                        }
                        Self::random(random, depth - 1)
                    })
                    .collect::<Vec<_>>()
            };
            let entries = |random: &mut Random| {
                (0..count)
                    .map(|_| {
                        let key = random.below(48) % if random.below(9) == 0 { 6 } else { 5 };
                        (KEYS[key], Self::random(random, depth - 1))
                    })
                    .collect::<Vec<_>>()
            };
            match random.below(if depth == 0 { 6 } else { 14 }) {
                0 | 1 => Self::Number(random.below(11), random.0.cast_signed()),
                2 => Self::Text("text".repeat(random.below(20))),
                3 => {
                    let odd = ["\0", "\u{e9}", "\u{ffff}", "\u{1f600}"][random.below(4)];
                    let [before, after] = [random.below(40), random.below(40)];
                    Self::Text(format!("{}{odd}{}", "a".repeat(before), "b".repeat(after)))
                }
                4 => match random.below(3) {
                    0 => Self::Bytes(vec![-7; random.below(40)]),
                    1 => Self::Ints(vec![-7; random.below(40)]),
                    _ => Self::Longs(vec![-7; random.below(40)]),
                },
                5 if random.below(4) == 0 => Self::Skipped,
                5 => Self::Text("a".repeat(random.below(9))),
                6 => Self::Items(children(random)),
                7 => Self::Elements(children(random)),
                8 => Self::Tuple(children(random)),
                9 => Self::Struct(entries(random)),
                10 | 11 => Self::Map(entries(random)),
                12 => Self::KeysAndValues(entries(random)),
                _ => Self::Optional(
                    (random.below(3) != 0).then(|| Box::new(Self::random(random, depth - 1))),
                ),
            }
        }
    }

    impl Serialize for Node {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            match self {
                Self::Number(0, value) => serializer.serialize_bool(*value > 0),
                Self::Number(1, value) => serializer.serialize_i8(*value as i8),
                Self::Number(2, value) => serializer.serialize_u8(*value as u8),
                Self::Number(3, value) => serializer.serialize_i16(*value as i16),
                Self::Number(4, value) => serializer.serialize_u16(*value as u16),
                Self::Number(5, value) => serializer.serialize_i32(*value as i32),
                Self::Number(6, value) => serializer.serialize_u32(*value as u32),
                Self::Number(7, value) => serializer.serialize_u64(*value as u64),
                Self::Number(8, value) => serializer.serialize_f32((*value % 3) as f32 * -0.0),
                Self::Number(9, value) => serializer.serialize_f64(*value as f64),
                Self::Number(_, value) => serializer.serialize_i64(*value),
                Self::Text(text) => serializer.serialize_str(text),
                Self::Items(items) => serializer.collect_seq(items),
                Self::Elements(items) => {
                    let mut list = serializer.serialize_seq(None)?;
                    for item in items {
                        list.serialize_element(item)?;
                    }
                    list.end()
                }
                Self::Tuple(items) => {
                    let mut list = serializer.serialize_tuple(items.len())?;
                    for item in items {
                        list.serialize_element(item)?;
                    }
                    list.end()
                }
                Self::Struct(entries) => {
                    let mut fields = serializer.serialize_struct("Node", entries.len())?;
                    for (key, value) in entries {
                        if matches!(value, Self::Skipped) {
                            fields.skip_field(key)?;
                        } else {
                            fields.serialize_field(key, value)?;
                        }
                    }
                    fields.end()
                }
                Self::Map(entries) => {
                    serializer.collect_map(entries.iter().map(|(key, value)| (key, value)))
                }
                Self::KeysAndValues(entries) => {
                    let mut map = serializer.serialize_map(None)?;
                    for (key, value) in entries {
                        map.serialize_key(key)?;
                        map.serialize_value(value)?;
                    }
                    map.end()
                }
                Self::Optional(value) => value.serialize(serializer),
                Self::Bytes(items) => nbt_byte_array(items, serializer),
                Self::Ints(items) => nbt_int_array(items, serializer),
                Self::Longs(items) => nbt_long_array(items, serializer),
                Self::Skipped => serializer.serialize_unit(),
            }
        }
    }

    fn assert_random_values_equal(seeds: std::ops::Range<u64>) {
        let count = seeds.end - seeds.start;
        let mut buffer = Vec::new();
        let passes = seeds
            .filter(|&seed| {
                let value = Node::random(&mut Random(seed), seed % 6);
                assert_equal(&value, &mut buffer)
            })
            .count();
        assert!(passes as u64 > count / 20, "{passes} of {count} pass");
    }

    #[test]
    fn the_fast_pass_gives_the_bytes_of_the_exact_writer() {
        assert_random_values_equal(0..3000);
    }

    mod exhaustive {
        #[test]
        fn the_fast_pass_gives_the_bytes_of_the_exact_writer() {
            super::assert_random_values_equal(0..60_000);
        }
    }

    #[test]
    fn a_common_value_does_not_leave_the_fast_pass() {
        let entries = || {
            vec![
                ("a", Node::Number(5, 7)),
                (KEYS[3], Node::Text("\u{1f600} text".to_owned())),
                (KEYS[4], Node::Optional(None)),
                ("Name", Node::Longs(vec![1; 90])),
            ]
        };
        let structs = || vec![Node::Struct(entries()), Node::Struct(entries())];
        for (name, fields) in [
            ("numbers", vec![("a", Node::Number(9, 7)); 1]),
            (
                "lists",
                vec![
                    ("a", Node::Items(structs())),
                    ("Name", Node::Elements(structs())),
                    (KEYS[2], Node::Tuple(structs())),
                    (KEYS[4], Node::Items(Vec::new())),
                ],
            ),
            (
                "maps",
                vec![("a", Node::Map(vec![("Name", Node::Struct(entries()))]))],
            ),
        ] {
            assert!(
                assert_equal(&Node::Struct(fields), &mut Vec::new()),
                "{name}"
            );
        }
    }

    #[test]
    fn a_buffer_of_each_length_takes_the_whole_value() {
        let value = Node::Struct(vec![
            ("a", Node::Items(vec![Node::Text("text".to_owned()); 3])),
            (KEYS[2], Node::Longs(vec![-7; 20])),
            (KEYS[3], Node::Number(1, 7)),
        ]);
        for head in [Head::Network, Head::File] {
            let expected = exact(&value, head).unwrap();
            for length in 0..expected.len() + 2 * SLACK {
                let mut buffer = vec![0xAA; length];
                for _ in 0..2 {
                    assert_eq!(overwrite(&value, &mut buffer, head), Ok(&*expected));
                }
                assert!(fast_writer::write_root(&value, &mut buffer, head).is_ok());
            }
        }
    }

    struct Changing {
        calls: Cell<usize>,
        period: usize,
        kinds: [Node; 2],
    }

    impl Serialize for Changing {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let call = self.calls.replace(self.calls.get() + 1);
            self.kinds[call / self.period % 2].serialize(serializer)
        }
    }

    struct Drained(Cell<usize>);

    impl Serialize for Drained {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let left = self.0.get();
            serializer.collect_seq((0..left).inspect(|_| self.0.set(self.0.get() - 1)))
        }
    }

    fn assert_whole<T: Serialize>(value: impl Fn() -> T) {
        let mut buffer = vec![0xAA; 4096];
        let mut out = Vec::new();
        assert_eq!(append(&value(), &mut out, Head::Network), Ok(()));
        let lent = overwrite(&value(), &mut buffer, Head::Network).unwrap();
        for bytes in [&*out, lent] {
            let mut rest = bytes;
            let tag = NetworkTag::read(&mut rest, &mut Budget::unlimited()).unwrap();
            assert!(rest.is_empty());
            assert_eq!(
                exact(&tag.tag().to_tag().unwrap(), Head::Network).unwrap(),
                bytes
            );
        }
    }

    #[test]
    fn a_value_that_changes_between_the_calls_gives_no_mixed_bytes() {
        let number = || Node::Number(5, 7);
        let text = || Node::Text("text".to_owned());
        for period in 1..12 {
            for first in 0..period {
                for kinds in [
                    [number, text],
                    [text, number],
                    [number, || Node::Number(10, 7)],
                    [text, || Node::Bytes(vec![7; 9])],
                    [
                        || Node::Struct(vec![("a", Node::Number(5, 7))]),
                        || Node::Items(vec![Node::Number(5, 7)]),
                    ],
                ] {
                    let changing = || Changing {
                        calls: Cell::new(first),
                        period,
                        kinds: kinds.map(|kind| kind()),
                    };
                    assert_whole(changing);
                    assert_whole(|| [changing(), changing(), changing()]);
                    assert_whole(|| vec![changing(), changing(), changing()]);
                    assert_whole(|| std::collections::BTreeMap::from([("a", changing())]));
                }
            }
        }
        assert_whole(|| Drained(Cell::new(9)));
        assert_whole(|| [Drained(Cell::new(9)), Drained(Cell::new(1))]);
    }
}
