use std::io::Cursor;

use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::{Error, Nbt};
use mcrs_minecraft_nbt_serde::{from_bytes_unnamed, to_bytes_unnamed};
use serde::{Deserialize, Serialize};

fn every_tag_kind() -> NbtCompound {
    let mut inner = NbtCompound::new();
    inner.put_string("inner", "value".to_string());

    let mut all = NbtCompound::new();
    all.put_byte("byte", -42);
    all.put_short("short", -1234);
    all.put_int("int", i32::MIN);
    all.put_long("long", i64::MIN);
    all.put_float("float", 1.5);
    all.put_double("double", -2.25);
    all.put_string("string", "é 🌍".to_string());
    all.put(
        "bytes",
        NbtTag::ByteArray(vec![0xDE, 0xAD].into_boxed_slice()),
    );
    all.put("ints", NbtTag::IntArray(vec![-5, 0, i32::MAX, i32::MIN]));
    all.put("longs", NbtTag::LongArray(vec![-5, 0, i64::MAX, i64::MIN]));
    all.put(
        "list",
        NbtTag::List(vec![NbtTag::Long(300), NbtTag::Long(-300)]),
    );
    all.put_component("compound", inner);
    all
}

fn read_unnamed(bytes: &[u8]) -> Result<Nbt, Error> {
    Nbt::read_unnamed(&mut NbtReadHelper::new(Cursor::new(bytes)))
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Wide {
    before: i32,
    skipped: NbtTag,
    after: i32,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Narrow {
    before: i32,
    after: i32,
}

#[test]
fn an_unknown_field_of_any_tag_kind_is_skipped() {
    let wide = Wide {
        before: -7,
        skipped: NbtTag::Compound(every_tag_kind()),
        after: 7,
    };
    let mut bytes = Vec::new();
    to_bytes_unnamed(&wide, &mut bytes).unwrap();

    let narrow: Narrow = from_bytes_unnamed(Cursor::new(bytes)).unwrap();
    assert_eq!(
        narrow,
        Narrow {
            before: -7,
            after: 7
        }
    );
}

struct Wire {
    tag: NbtTag,
    payload: &'static [u8],
}

#[test]
fn each_tag_kind_has_its_big_endian_bytes() {
    let cases = [
        Wire {
            tag: NbtTag::Short(0x1234),
            payload: &[0x12, 0x34],
        },
        Wire {
            tag: NbtTag::Int(-1),
            payload: &[0xFF, 0xFF, 0xFF, 0xFF],
        },
        Wire {
            tag: NbtTag::Int(64),
            payload: &[0, 0, 0, 0x40],
        },
        Wire {
            tag: NbtTag::Int(i32::MIN),
            payload: &[0x80, 0, 0, 0],
        },
        Wire {
            tag: NbtTag::Long(-2),
            payload: &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE],
        },
        Wire {
            tag: NbtTag::Long(i64::MAX),
            payload: &[0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        },
        Wire {
            tag: NbtTag::Float(1.0),
            payload: &[0x3F, 0x80, 0, 0],
        },
        Wire {
            tag: NbtTag::String("é".to_string()),
            payload: &[0, 2, 0xC3, 0xA9],
        },
        Wire {
            tag: NbtTag::IntArray(vec![1, -1]),
            payload: &[0, 0, 0, 2, 0, 0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF],
        },
        Wire {
            tag: NbtTag::LongArray(vec![-1]),
            payload: &[0, 0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        },
    ];

    for Wire { tag, payload } in &cases {
        let mut compound = NbtCompound::new();
        compound.put("k", tag.clone());
        let nbt = Nbt::new(String::new(), compound);

        let mut expected = vec![0x0A, tag.get_type_id(), 0, 1, b'k'];
        expected.extend_from_slice(payload);
        expected.push(0);

        assert_eq!(nbt.write_unnamed().unwrap().as_ref(), expected, "{tag:?}");
        assert_eq!(read_unnamed(&expected).unwrap(), nbt, "{tag:?}");
    }
}

#[test]
fn malformed_input_is_an_error_a_caller_can_match() {
    let negative_length = read_unnamed(&[0x0A, 0x07, 0, 1, b'k', 0xFF, 0xFF, 0xFF, 0xFF]);
    assert!(matches!(negative_length, Err(Error::NegativeLength(-1))));

    let invalid_string = read_unnamed(&[0x0A, 0x08, 0, 1, b'k', 0, 1, 0xFF]);
    assert!(matches!(invalid_string, Err(Error::Cesu8DecodingError)));
}
