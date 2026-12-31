use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::{NbtTag, TagRef};
use mcrs_minecraft_nbt_serde::{
    from_file, from_tag, nbt_int_array, nbt_long_array, to_nbt_compound, write_file,
};
use mcrs_minecraft_resource::Registered;
use mcrs_minecraft_resource::{RegistryKey, rl};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Circle,
    Square,
    Hexagon,
    Blob,
}

impl Shape {
    fn read(location: &str) -> Option<Self> {
        [Self::Circle, Self::Square, Self::Hexagon, Self::Blob]
            .into_iter()
            .find(|shape| shape.as_static_str() == location)
    }

    const fn as_static_str(self) -> &'static str {
        match self {
            Self::Circle => "minecraft:circle",
            Self::Square => "minecraft:square",
            Self::Hexagon => "minecraft:hexagon",
            Self::Blob => "minecraft:blob",
        }
    }
}

impl Registered for Shape {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:shape"));
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    length: u32,
}

#[data_value(registry = Shape, unsupported(Blob))]
#[derive(Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
enum Figure {
    Circle,
    Square(Side),
    Hexagon {
        edge: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    #[data_value(id = "mcrs:wobbly")]
    Wobbly {
        jitter: f32,
    },
}

const UNKNOWN: &str = "Unknown registry key in ResourceKey[minecraft:root / minecraft:shape]";

#[test]
fn a_registry_value_reads_and_writes_by_its_entry() {
    let square = Figure::Square(Side { length: 3 });
    let hexagon = Figure::Hexagon {
        edge: 6,
        label: Some("h".into()),
    };
    let wobbly = Figure::Wobbly { jitter: 0.5 };
    let cases: [(&str, Result<Figure, &str>); 12] = [
        (r#"{"type":"minecraft:circle"}"#, Ok(Figure::Circle)),
        (r#"{"type":"circle"}"#, Ok(Figure::Circle)),
        (
            r#"{"type":"minecraft:circle","radius":1}"#,
            Ok(Figure::Circle),
        ),
        (
            r#"{"length":3,"type":"minecraft:square"}"#,
            Ok(square.clone()),
        ),
        (
            r#"{"edge":6,"type":"hexagon","label":"h"}"#,
            Ok(hexagon.clone()),
        ),
        (r#"{"type":"mcrs:wobbly","jitter":0.5}"#, Ok(wobbly.clone())),
        (
            r#"{"type":"minecraft:blob"}"#,
            Err("minecraft:blob is not supported"),
        ),
        (
            r#"{"type":"minecraft:cone"}"#,
            Err(
                "Unknown registry key in ResourceKey[minecraft:root / minecraft:shape]: minecraft:cone",
            ),
        ),
        (
            r#"{"type":"mcrs:cone"}"#,
            Err("Unknown registry key in ResourceKey[minecraft:root / minecraft:shape]: mcrs:cone"),
        ),
        (r#"{"type":"minecraft:wobbly","jitter":0.5}"#, Err(UNKNOWN)),
        (r#"{"edge":6}"#, Err("missing field `type`")),
        (
            r#"{"type":"minecraft:hexagon","edge":6,"sides":6}"#,
            Err("unknown field `sides`"),
        ),
    ];
    for (json, expected) in cases {
        let read = serde_json::from_str::<Figure>(json).map_err(|error| error.to_string());
        match expected {
            Ok(value) => assert_eq!(read, Ok(value), "{json}"),
            Err(text) => {
                let error = read.expect_err(json);
                assert!(error.contains(text), "{json}: {error}");
            }
        }
    }

    for value in [Figure::Circle, square, hexagon, wobbly] {
        let json = serde_json::to_string(&value).unwrap();
        assert!(json.starts_with(r#"{"type":""#), "{json}");
        assert_eq!(serde_json::from_str::<Figure>(&json).unwrap(), value);
    }
    assert_eq!(
        serde_json::to_string(&Figure::Circle).unwrap(),
        r#"{"type":"minecraft:circle"}"#
    );
    assert_eq!(Wide::Square.kind(), Shape::Square);
    assert_eq!(Wide::KINDS, [Shape::Circle, Shape::Square, Shape::Hexagon]);
}

#[data_value(registry = Shape, unsupported(Blob))]
#[derive(Debug, Clone, PartialEq)]
enum Wide {
    Circle {
        byte: i8,
        short: i16,
        int: i32,
        long: i64,
        float: f32,
        double: f64,
        text: String,
        #[serde(serialize_with = "nbt_int_array")]
        ints: Vec<i32>,
        #[serde(serialize_with = "nbt_long_array")]
        longs: Vec<i64>,
        tags: NbtCompound,
    },
    Square,
    Hexagon,
}

#[test]
fn a_registry_value_keeps_its_nbt_tag_types() {
    let mut tags = NbtCompound::new();
    tags.insert("byte", -3_i8);
    tags.insert("short", 300_i16);
    tags.insert("int", 70_000);
    tags.insert("long", 5_000_000_000_i64);
    tags.insert("float", 1.5_f32);
    tags.insert("double", 2.25);
    tags.insert("string", NbtTag::String("text".into()));
    tags.insert(
        "bytes",
        NbtTag::ByteArray(vec![1, 200, 3].into_boxed_slice()),
    );
    tags.insert("ints", NbtTag::from(vec![1, -2, 70_000]));
    tags.insert("longs", NbtTag::from(vec![1_i64, -2, 5_000_000_000]));
    tags.insert("list", vec![NbtTag::Int(1), NbtTag::Int(2)]);
    let mut inner = NbtCompound::new();
    inner.insert("inner", 4_i16);
    tags.insert("compound", inner);

    let value = Wide::Circle {
        byte: -3,
        short: 300,
        int: 70_000,
        long: 5_000_000_000,
        float: 1.5,
        double: 2.25,
        text: "text".into(),
        ints: vec![1, -2, 70_000],
        longs: vec![1, -2, 5_000_000_000],
        tags,
    };
    let written = to_nbt_compound(&value).unwrap();
    assert_eq!(written.get_str("type").as_deref(), Some("minecraft:circle"));
    assert_eq!(written.get("int"), Some(TagRef::Int(70_000)));

    let from_memory: Wide = from_tag(NbtTag::Compound(written.clone())).unwrap();
    assert_eq!(from_memory, value);
    assert_eq!(to_nbt_compound(&from_memory).unwrap(), written);

    let mut bytes = Vec::new();
    write_file(&value, &mut bytes).unwrap();
    let from_file: Wide = from_file(&bytes, &mut Budget::unlimited()).unwrap();
    assert_eq!(from_file, value);
    assert_eq!(to_nbt_compound(&from_file).unwrap(), written);
}
