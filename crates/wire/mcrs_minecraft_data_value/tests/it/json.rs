use std::collections::BTreeMap;
use std::fmt::Debug;

use mcrs_minecraft_data_value::{DataValue, data_value};
use serde::Deserialize;
use serde::de::DeserializeOwned;

#[data_value]
#[derive(Debug, PartialEq, Deserialize)]
struct Entry {
    weight: Option<i32>,
    #[serde(flatten)]
    place: Place,
    #[serde(flatten)]
    kind: Kind<i32>,
}

#[data_value]
#[derive(Debug, PartialEq, Deserialize)]
struct Place {
    x: Option<i32>,
}

#[data_value]
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Kind<T> {
    Many { items: Vec<T> },
    One { item: Option<T> },
}

#[data_value]
#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged, expecting = "a number, a text or a place")]
enum Choice {
    Number(i64),
    Text(String),
    At { x: Option<i32>, z: i32 },
}

#[derive(Debug, PartialEq, Deserialize)]
struct File {
    required: i32,
    #[serde(default)]
    list: Vec<i32>,
    #[serde(default)]
    map: BTreeMap<String, i32>,
    #[serde(default)]
    nested: Vec<Inner>,
    variant: Option<Variant>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Inner {
    #[serde(default)]
    weight: i32,
}

#[derive(Debug, PartialEq, Deserialize)]
enum Variant {
    Struct {
        #[serde(default)]
        add: bool,
    },
}

fn read<T: DeserializeOwned + Debug>(text: &str) -> Result<T, String> {
    let streamed = serde_json::from_str::<DataValue>(text).map_err(|error| error.to_string())?;
    streamed
        .read::<T, serde_json::Error>()
        .map_err(|error| error.to_string())
}

#[track_caller]
fn check<T: DeserializeOwned + Debug + PartialEq>(cases: &[(&str, Result<T, &str>)]) {
    for (text, expected) in cases {
        let read = read::<T>(text);
        match (&read, expected) {
            (Ok(value), Ok(expected)) => assert_eq!(value, expected, "{text}"),
            (Err(error), Err(expected)) => {
                assert!(error.starts_with(expected), "{text}: {error}");
            }
            _ => panic!("{text}: {read:?} is not {expected:?}"),
        }
    }
}

#[test]
fn a_held_json_value_reads_by_one_table() {
    let entry = |weight, x, kind| Entry {
        weight,
        place: Place { x },
        kind,
    };
    check(&[
        (
            r#"{"type":"One","item":3,"x":1,"weight":2}"#,
            Ok(entry(Some(2), Some(1), Kind::One { item: Some(3) })),
        ),
        (
            r#"{"type":"One","item":null,"x":null,"weight":null,"other":null}"#,
            Ok(entry(None, None, Kind::One { item: None })),
        ),
        (r#"{"type":"Many","items":[1,null]}"#, Err("items[1]: ")),
        (
            r#"{"type":"One","item":1,"extra":1}"#,
            Err("unknown field `extra`"),
        ),
        (
            r#"{"type":3,"weight":"a","weight":1,"type":"One"}"#,
            Ok(entry(Some(1), None, Kind::One { item: None })),
        ),
        (
            r#"{"type":"One","item":{"x":1},"item":4}"#,
            Ok(entry(None, None, Kind::One { item: Some(4) })),
        ),
        (r#"{"item":1}"#, Err("missing field `type`")),
        (
            r#"{"type":"One","weight":1,"weight":"a"}"#,
            Err("weight: invalid type"),
        ),
        (
            r#"{"type":"One","weight":"a"}"#,
            Err("weight: invalid type"),
        ),
    ]);
    check(&[
        ("1", Ok(Choice::Number(1))),
        (r#""a""#, Ok(Choice::Text("a".into()))),
        (r#"{"x":null,"z":1.0}"#, Ok(Choice::At { x: None, z: 1 })),
        ("null", Err("null is not a value")),
        ("true", Err("a number, a text or a place")),
    ]);
    check(&[
        ("[1, 2]", Ok(vec![Some(1), Some(2)])),
        ("[1, null]", Err("[1]: null is not a value")),
    ]);
    check(&[
        (
            r#"{"a":1}"#,
            Ok(BTreeMap::from([("a".to_owned(), Some(1))])),
        ),
        (r#"{"a":null}"#, Err("a: null is not a value")),
    ]);
    check(&[
        ("1.0", Ok(1_i32)),
        ("-0.0", Ok(0)),
        ("1.5", Err("invalid type: floating point")),
        ("3e9", Err("invalid value")),
    ]);
    check(&[("1.0", Ok(1_u8)), ("-1", Err("invalid value"))]);
    check(&[
        ("9223372036854775808", Ok(1_u64 << 63)),
        ("18446744073709551615", Ok(u64::MAX)),
    ]);
    check(&[
        ("9223372036854775808", Err("invalid value")),
        ("-9223372036854775809", Err("invalid type: floating point")),
        ("-9223372036854775808", Ok(i64::MIN)),
    ]);
    check(&[("1", Ok(1.0_f64)), ("1.5", Ok(1.5))]);
}

#[test]
fn a_repeated_key_keeps_its_first_position_and_takes_its_last_value_at_each_depth() {
    let held = |text| serde_json::from_str::<DataValue>(text).unwrap();
    let many = |last: &str| {
        let entries: Vec<_> = (0..40).map(|key| format!(r#""{key}":{key}"#)).collect();
        format!("{{{}{last}}}", entries.join(","))
    };
    for (repeated, folded) in [
        (r#"{"b":1,"a":2,"b":null,"a":[3]}"#, r#"{"b":null,"a":[3]}"#),
        (
            r#"[{"in":{"a":"x","b":2,"a":3}}]"#,
            r#"[{"in":{"a":3,"b":2}}]"#,
        ),
        (
            &many(r#","0":"last""#),
            &many("").replacen(r#""0":0"#, r#""0":"last""#, 1),
        ),
    ] {
        assert_eq!(held(repeated), held(folded), "{repeated}");
    }
}

#[test]
fn a_null_in_a_field_of_a_struct_reads_as_an_absent_field() {
    let file = |nested, variant| File {
        required: 1,
        list: Vec::new(),
        map: BTreeMap::new(),
        nested,
        variant,
    };
    check(&[
        (r#"{"required":1,"list":null}"#, Ok(file(vec![], None))),
        (r#"{"required":1,"map":null}"#, Ok(file(vec![], None))),
        (r#"{"required":1,"zzz":null}"#, Ok(file(vec![], None))),
        (r#"{"required":1,"zzz":[null]}"#, Ok(file(vec![], None))),
        (
            r#"{"required":1,"nested":[{"weight":null}]}"#,
            Ok(file(vec![Inner { weight: 0 }], None)),
        ),
        (
            r#"{"required":1,"variant":{"Struct":{"add":null}}}"#,
            Ok(file(vec![], Some(Variant::Struct { add: false }))),
        ),
        (r#"{"required":null}"#, Err("missing field `required`")),
        (r#"{"required":1,"list":[null]}"#, Err("list[0]: ")),
        (r#"{"required":1,"nested":[null]}"#, Err("nested[0]: ")),
    ]);
}
