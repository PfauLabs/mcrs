use std::collections::{BTreeMap, HashMap};
use std::fmt;

use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt_serde::{self as nbt_serde, List};
use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::support::{
    AnyCompound, AnyTag, ByteArray, Fault, IntArray, LongArray, Seen, assert_reads, assert_refused,
    each_source, from_file, from_network, from_tree, hex, tag, tag_of, tag_of_value, written,
};

#[derive(Deserialize, Debug, PartialEq)]
struct Field<T> {
    a: T,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Absent {
    a: Option<i32>,
}

#[derive(Debug, PartialEq)]
struct Blob(Vec<u8>);

impl<'de> Deserialize<'de> for Blob {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;

        impl<'de> Visitor<'de> for Read {
            type Value = Blob;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("bytes")
            }

            fn visit_bytes<E>(self, bytes: &[u8]) -> Result<Blob, E> {
                Ok(Blob(bytes.to_vec()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Blob, A::Error> {
                let mut bytes = Vec::new();
                while let Some(byte) = seq.next_element()? {
                    bytes.push(byte);
                }
                Ok(Blob(bytes))
            }
        }

        deserializer.deserialize_bytes(Read)
    }
}

#[derive(Deserialize, Debug, PartialEq)]
enum Status {
    #[serde(rename = "minecraft:full")]
    Full,
    A,
}

#[test]
fn an_absent_key_is_none_and_a_present_key_is_some() {
    assert_reads("0a00", Absent { a: None });
    assert_reads("0a030001610000000100", Absent { a: Some(1) });
}

#[test]
fn each_type_reads_from_its_tag_kind() {
    assert_reads("0101", true);
    assert_reads("08000161", 'a');
    assert_reads("080003e282ac", "\u{20ac}".to_owned());
    assert_reads("07000000020708", Blob(vec![7, 8]));
    assert_reads("0901000000020708", Blob(vec![7, 8]));
    assert_reads("0903000000020000000100000002", vec![1i32, 2]);
    assert_reads("0b000000020000000100000002", vec![1i32, 2]);
    assert_reads("0c0000000100000000000000ff", vec![255i64]);
    assert_reads("07000000 02ff01", vec![-1i8, 1]);
    assert_reads("09020000000200010002", (1i16, 2i16));
    assert_reads("0b000000020000000100000002", (1i32, 2i32));
    assert_reads("0700000001ff", ByteArray(vec![-1]));
    assert_reads("0b00000001ffffffff", IntArray(vec![-1]));
    assert_reads("0c00000001ffffffffffffffff", LongArray(vec![-1]));
    assert_reads("0a010001610100", BTreeMap::from([("a".to_owned(), 1i8)]));
    assert_reads("0a010001610100", Field { a: 1i8 });
    assert_reads("08000141", Status::A);
    assert_reads("08000e6d696e6563726166743a66756c6c", Status::Full);
}

#[test]
fn a_128_bit_integer_is_not_read() {
    assert_refused::<i128>("040000000000000001");
    assert_refused::<u128>("040000000000000001");
}

#[test]
fn a_tree_read_of_an_unsigned_field_keeps_the_bits_of_the_tag() {
    assert_eq!(from_tree::<u8>(&hex("01ff")), Ok(u8::MAX));
    assert_eq!(from_tree::<u16>(&hex("02ffff")), Ok(u16::MAX));
    assert_eq!(from_tree::<u32>(&hex("03ffffffff")), Ok(u32::MAX));
    assert_eq!(from_tree::<u64>(&hex("04ffffffffffffffff")), Ok(u64::MAX));
    assert_eq!(from_tree::<u32>(&hex("063ff0000000000000")), Ok(1));
}

#[test]
fn an_unsigned_byte_is_read_from_a_byte_list() {
    assert_reads(
        "0a 09 0001 61 01 00000002 01ff 00",
        Field { a: vec![1u8, 0xff] },
    );
    assert_eq!(
        from_network::<Field<Vec<u8>>>(&hex("0a 07 0001 61 00000002 01ff 00")),
        Ok(Field { a: vec![1, 0xff] })
    );
}

#[test]
fn a_string_is_no_number_and_a_number_is_no_compound() {
    let string = "08000134";
    assert_refused::<i8>(string);
    assert_refused::<i16>(string);
    assert_refused::<i32>(string);
    assert_refused::<i64>(string);
    assert_refused::<f32>(string);
    assert_refused::<f64>(string);
    assert_refused::<i32>("090300000001 00000001");
    assert_refused::<i64>("0a00");
    assert_refused::<Field<i32>>("0300000004");
    assert_refused::<Field<i64>>("0a080001610001 3400");
}

#[test]
fn an_absent_root_read_from_bytes_is_an_error() {
    assert_eq!(
        from_network::<AnyTag>(&hex("00")).map_err(|error| error.fault),
        Err(Fault::AbsentRoot)
    );
}

#[test]
fn the_root_of_a_file_read_is_a_compound() {
    let read = from_file::<i32>(&hex("03fffffff9"));
    assert_eq!(read.map_err(|error| error.fault), Err(Fault::RootKind));
}

#[test]
fn an_unnamed_root_may_be_any_tag_but_end() {
    assert_reads(
        "090800000002000b6d696e6563726166743a61000b6d696e6563726166743a62",
        vec!["minecraft:a".to_owned(), "minecraft:b".to_owned()],
    );
    assert_reads("0800067b783a31627d", "{x:1b}".to_owned());
    assert_reads("03fffffff9", -7i32);
    assert_refused::<Field<i32>>("03fffffff9");
}

#[derive(Deserialize, Debug, PartialEq)]
struct Around {
    before: i32,
    after: i32,
}

#[test]
fn an_unknown_field_of_any_tag_kind_is_skipped() {
    let skipped = [
        "010001 78 ff",
        "020001 78 ffff",
        "030001 78 ffffffff",
        "040001 78 ffffffffffffffff",
        "050001 78 3f800000",
        "060001 78 3ff0000000000000",
        "070001 78 00000002 0102",
        "080001 78 0002 6869",
        "090001 78 03 00000001 00000001",
        "090001 78 0a 00000001 010001 61 01 00",
        "0a0001 78 010001 61 01 00",
        "0b0001 78 00000001 00000001",
        "0c0001 78 00000001 0000000000000001",
    ];
    for entry in skipped {
        let hex = format!("0a 030006 6265666f7265 fffffff9 {entry} 030005 6166746572 00000007 00");
        assert_reads(
            &hex,
            Around {
                before: -7,
                after: 7,
            },
        );
    }
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(untagged)]
enum Entry {
    Name(String),
    State { id: String },
}

#[test]
fn a_wrapped_list_element_reads_as_the_value_it_wraps() {
    let hex = "0a09000770616c65747465 0a00000002 \
               080000 0001 61 00 \
               080002 6964 0001 62 00 00";
    #[derive(Deserialize, Debug, PartialEq)]
    struct Palette {
        palette: Vec<Entry>,
    }
    assert_reads(
        hex,
        Palette {
            palette: vec![
                Entry::Name("a".to_owned()),
                Entry::State { id: "b".to_owned() },
            ],
        },
    );
}

#[test]
fn a_wrapped_compound_of_a_list_reads_as_the_compound_it_wraps() {
    let cases: [(&str, &[&str], Option<&[&str]>); 12] = [
        (
            "ordinary",
            &["0100016101 00", "0100016202 00"],
            Some(&["0100016101 00", "0100016202 00"]),
        ),
        (
            "wrapped",
            &["0a0000 0100016101 00 00", "0a0000 0100016202 00 00"],
            Some(&["0100016101 00", "0100016202 00"]),
        ),
        (
            "mixed",
            &["0100016101 00", "0a0000 0100016202 00 00", "00"],
            Some(&["0100016101 00", "0100016202 00", "00"]),
        ),
        ("a wrapped empty compound", &["0a0000 00 00"], Some(&["00"])),
        (
            "two wrappers",
            &["0a0000 0a0000 0100016101 00 00 00"],
            Some(&["0a0000 0100016101 00 00"]),
        ),
        (
            "a repeated empty key",
            &["01000005 0a0000 0100016101 00 00"],
            Some(&["0100016101 00"]),
        ),
        (
            "an empty key before another key",
            &["0a0000 00 0100016101 00"],
            Some(&["0a0000 00 0100016101 00"]),
        ),
        (
            "an empty key after another key",
            &["0100016101 0a0000 00 00"],
            Some(&["0100016101 0a0000 00 00"]),
        ),
        ("a wrapped number", &["01000005 00"], None),
        (
            "a wrapped number after a compound",
            &["0100016101 00", "01000005 00"],
            None,
        ),
        ("a wrapped list", &["090000 0000000000 00"], None),
        (
            "a repeated empty key that ends with a number",
            &["0a0000 00 01000005 00"],
            None,
        ),
    ];
    for (name, elements, expected) in cases {
        let bytes = [
            hex("0a 09000161 0a 000000"),
            vec![elements.len() as u8],
            hex(&elements.concat()),
            hex("00"),
        ]
        .concat();
        let expected = expected.map(|compounds| {
            let compounds = compounds.iter().map(|entries| hex(&format!("0a{entries}")));
            compounds
                .map(|bytes| from_tree::<AnyCompound>(&bytes).expect("a compound"))
                .collect::<Vec<_>>()
        });
        let reads = each_source::<Field<Vec<AnyCompound>>>(&bytes);
        let [_, _, (_, tree)] = &reads;
        for (source, read) in &reads {
            assert_eq!(read, tree, "{name}: {source}");
            assert_eq!(
                read.as_ref().ok().map(|field| &field.a),
                expected.as_ref(),
                "{name}: {source}"
            );
        }
        let lent = nbt_serde::from_network::<Field<List<'_, AnyCompound>>>(
            &mut &bytes[..],
            &mut Budget::unlimited(),
        );
        assert_eq!(
            lent.ok().map(|field| field.a.iter().collect::<Vec<_>>()),
            expected,
            "{name}: a list that the input lends"
        );
    }
}

#[test]
fn a_compound_outside_a_list_keeps_the_form_of_a_wrapper() {
    let wrapper = "0a0000 0100016101 00 00";
    let expected = tag_of(&hex(&format!("0a{wrapper}")));
    for (source, read) in each_source::<AnyCompound>(&hex(&format!("0a{wrapper}"))) {
        assert_eq!(
            read.map(AnyTag::Compound).as_ref(),
            Ok(&expected),
            "{source}"
        );
    }
    for (source, read) in
        each_source::<Field<AnyCompound>>(&hex(&format!("0a 0a000161 {wrapper} 00")))
    {
        assert_eq!(
            read.map(|field| AnyTag::Compound(field.a)).as_ref(),
            Ok(&expected),
            "{source}"
        );
    }
}

#[test]
fn a_list_of_wrapper_shaped_compounds_keeps_one_wrapper_of_each() {
    let bytes = "090a000000020a0000080000000964656570736c6174650000080002696400066c696368656e00";
    let (_, read) = each_source::<AnyTag>(&hex(bytes))
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(written(&read.unwrap()), Some(hex(bytes)));
}

#[test]
fn a_free_field_keeps_the_tag_as_it_is_stored() {
    let bytes = "0a0a0001 61 01000162 01 040001 6c 0000000000000001 060001 64 3ff0000000000000 \
                 0c0001 71 00000001 0000000000000009 00 00";
    for (source, read) in each_source::<Field<AnyCompound>>(&hex(bytes)) {
        let value = read.unwrap().a;
        assert_eq!(
            written(&value),
            Some(hex(
                "0a010001620104 00016c000000000000000106000164 3ff0000000000000 \
                 0c000171000000010000000000000009 00"
            )),
            "{source}"
        );
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "id")]
enum Tagged {
    A { data: AnyCompound, payload: AnyTag },
}

#[test]
fn a_buffered_tag_keeps_its_binary_widths() {
    let value = Tagged::A {
        data: from_network(&hex(
            "0a0400016c0000000000000001060001643ff00000000000000300016900000005 00",
        ))
        .unwrap(),
        payload: tag("04ffffffffffffffff"),
    };
    let bytes = written(&value).unwrap();
    for (source, read) in each_source::<Tagged>(&bytes) {
        assert_eq!(read.as_ref(), Ok(&value), "{source}");
    }
    assert_eq!(from_tree::<Tagged>(&bytes), Ok(value));
}

#[test]
fn json_keeps_the_width_of_the_format_and_writes_an_array_as_a_list() {
    let json: Tagged =
        serde_json::from_str(r#"{"id":"A","data":{"l":1,"d":1.0,"i":5},"payload":-1}"#).unwrap();
    let wide = Tagged::A {
        data: from_network(&hex(
            "0a0400016c0000000000000001 060001643ff0000000000000 0400016900000000 00000005 00",
        ))
        .unwrap(),
        payload: tag("04ffffffffffffffff"),
    };
    assert_eq!(json, wide);

    let arrays = tag("0a 070001 62 00000003 0102ff 0b0001 69 00000001 ffffffff \
                       0c0001 6c 00000001 8000000000000000 090001 78 03 00000001 00000001 00");
    assert_eq!(
        serde_json::to_string(&arrays).unwrap(),
        r#"{"b":[1,2,-1],"i":[-1],"l":[-9223372036854775808],"x":[1]}"#
    );
}

#[test]
fn a_map_of_a_repeated_key_takes_the_last_value() {
    let bytes = "0a0300016100000001030001610000000200";
    assert_reads(bytes, HashMap::from([("a".to_owned(), 2i32)]));
}

#[test]
fn a_typed_value_reads_back_from_its_own_bytes_and_tree() {
    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    struct Value {
        byte: i8,
        flag: bool,
        text: String,
        ints: IntArray,
        longs: LongArray,
        bytes: ByteArray,
        list: Vec<f32>,
        nested: Option<Box<Value>>,
        missing: Option<i32>,
        tag: AnyTag,
    }

    let value = Value {
        byte: -3,
        flag: true,
        text: "hi".to_owned(),
        ints: IntArray(vec![1, -2]),
        longs: LongArray(vec![i64::MIN]),
        bytes: ByteArray(vec![0, -1]),
        list: vec![1.5, -2.0],
        nested: Some(Box::new(Value {
            byte: 1,
            flag: false,
            text: String::new(),
            ints: IntArray(Vec::new()),
            longs: LongArray(Vec::new()),
            bytes: ByteArray(Vec::new()),
            list: Vec::new(),
            nested: None,
            missing: Some(7),
            tag: tag("09 0a 00000002 08 0000 0001 61 00 03 0000 00000001 00"),
        })),
        missing: None,
        tag: tag("0a00"),
    };
    let bytes = written(&value).unwrap();
    for (source, read) in each_source::<Value>(&bytes) {
        assert_eq!(read.as_ref(), Ok(&value), "{source}");
    }
    assert_eq!(
        tag_of_value(&value),
        tag_of_value(&from_tree::<Value>(&bytes).unwrap())
    );
}

#[test]
fn an_array_is_handed_over_whole_with_the_kind_of_its_elements() {
    let arrays = [
        ("07000000030102ff", "byte", "0102ff"),
        ("0b0000000200000001fffffffe", "int", "00000001fffffffe"),
        (
            "0c0000000280000000000000000000000000000009",
            "long",
            "80000000000000000000000000000009",
        ),
        ("0c00000000", "long", ""),
    ];
    for (bytes, kind, payload) in arrays {
        let hex = format!("0a{}0001 61{}00", &bytes[..2], &bytes[2..]);
        assert_reads(
            &hex,
            Field {
                a: Seen::Array(kind, crate::support::hex(payload)),
            },
        );
    }
}

#[test]
fn a_value_that_is_no_array_is_handed_over_unread() {
    let others = [
        "09040000000200000000000000010000000000000002",
        "09010000000201 02",
        "090000000000",
        "0300000007",
        "080005736576656e",
        "0a06000161 3fe0000000000000 00",
    ];
    for bytes in others {
        let hex = format!("0a{}0001 61{}00", &bytes[..2], &bytes[2..]);
        assert_reads(
            &hex,
            Field {
                a: Seen::Other(tag(bytes)),
            },
        );
    }
}

#[derive(Debug, PartialEq)]
struct Name(String);

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Named;

        impl Visitor<'_> for Named {
            type Value = Name;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a name")
            }

            fn visit_str<E>(self, name: &str) -> Result<Name, E> {
                Ok(Name(name.to_owned()))
            }
        }

        deserializer.deserialize_identifier(Named)
    }
}

#[derive(Deserialize, Debug, PartialEq)]
struct Stored<T> {
    data: T,
    after: i32,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Tolerant {
    #[serde(deserialize_with = "status_or_none")]
    data: Option<Status>,
    after: i32,
}

fn status_or_none<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Status>, D::Error> {
    Ok(Status::deserialize(deserializer).ok())
}

fn stored(value: &str) -> String {
    let (kind, payload) = value.split_at(2);
    format!("0a{kind}000464617461{payload}0300056166746572 0000000700")
}

#[track_caller]
fn assert_the_same_error<T>(value: &str, expected: &str)
where
    T: for<'de> Deserialize<'de> + fmt::Debug,
{
    let bytes = hex(&stored(value));
    let sources = each_source::<Stored<T>>(&bytes);
    let messages = sources.map(|(source, read)| (source, read.expect_err(value).message));
    let [(_, streamed), ..] = &messages;
    assert!(streamed.contains(expected), "{value}: {streamed}");
    for (source, message) in &messages {
        if *source != "slice" {
            assert_eq!(message, streamed, "{source}: {value}");
        }
    }
}

#[test]
fn an_enum_or_identifier_reads_from_a_string_and_the_fields_after_it_still_read() {
    assert_reads(
        &stored("08000141"),
        Stored {
            data: Status::A,
            after: 7,
        },
    );
    assert_reads(
        &stored("08000141"),
        Stored {
            data: Name("A".to_owned()),
            after: 7,
        },
    );
    assert_the_same_error::<Status>("08000142", "unknown variant");
}

const NUMBERS: &[&str] = &[
    "0300000007",
    "0300014100",
    "0101",
    "040001410000000000",
    "063fe0000000000000",
];

#[test]
fn a_tag_of_another_kind_is_a_type_error_for_an_enum_or_identifier() {
    let others = [
        "0300000007",
        "0300014100",
        "0101",
        "040001410000000000",
        "063fe0000000000000",
        "0700000003000141",
        "0700000000",
        "0b0000000100014100",
        "0c000000010000000000000001",
        "09080000000100 0141",
        "090000000000",
    ];
    for value in others {
        assert_the_same_error::<Status>(value, "invalid type");
        if !NUMBERS.contains(&value) {
            continue;
        }
        for (source, read) in each_source::<Tolerant>(&hex(&stored(value))) {
            let passed_over = Tolerant {
                data: None,
                after: 7,
            };
            assert_eq!(read, Ok(passed_over), "{source}: {value}");
        }
    }
    for value in [
        "0300014100",
        "0700000003000141",
        "090800000001000141",
        "0a00",
    ] {
        assert_the_same_error::<Name>(value, "invalid type");
    }
}

#[test]
fn an_array_in_place_of_an_enum_that_declares_more_than_the_input_is_an_error() {
    let bytes =
        hex("0a0000 0700046461746100 0e6d696e6563726166743a66756c6c030005616674657200 00000700");
    let error = from_file::<Stored<Status>>(&bytes).expect_err("a truncated array");
    assert_eq!(error.fault, Fault::Truncated, "{error:?}");
    assert!(from_file::<Tolerant>(&bytes).is_err());
}

#[test]
fn a_variant_with_a_payload_reads_from_a_tree_compound_with_one_entry() {
    #[derive(Deserialize, Debug, PartialEq)]
    enum Kind {
        Newtype(i32),
        Tuple(i32, i32),
        Struct { x: i32 },
    }
    for (bytes, expected) in [
        ("0a 030007 4e657774797065 00000001 00", Kind::Newtype(1)),
        (
            "0a 0b0005 5475706c65 00000002 00000001 00000002 00",
            Kind::Tuple(1, 2),
        ),
        (
            "0a 0a0006 537472756374 030001 78 00000001 00 00",
            Kind::Struct { x: 1 },
        ),
    ] {
        assert_eq!(from_tree::<Kind>(&hex(bytes)), Ok(expected), "{bytes}");
    }
}

#[test]
fn a_tree_reads_back_a_list_of_arrays_as_itself() {
    let bytes = hex("09 07 00000002 00000002 0102 00000000");
    assert_eq!(from_tree::<AnyTag>(&bytes), Ok(tag_of(&bytes)));
}
