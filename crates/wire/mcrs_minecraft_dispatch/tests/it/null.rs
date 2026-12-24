use std::collections::BTreeMap;

use mcrs_minecraft_dispatch::{Buffered, BufferedDeserializer};
use serde::Deserialize;
use serde::de::value::Error;

#[derive(Debug, PartialEq, Deserialize)]
struct File {
    required: i32,
    #[serde(default)]
    flag: bool,
    #[serde(default)]
    list: Vec<i32>,
    #[serde(default)]
    map: BTreeMap<String, Option<i32>>,
    #[serde(default)]
    nested: Vec<Inner>,
    #[serde(default)]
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

#[test]
fn a_null_in_a_field_of_a_struct_reads_as_an_absent_field() {
    let decode = |json: &str| {
        let buffered: Buffered = serde_json::from_str(json).expect("the row is JSON");
        File::deserialize(BufferedDeserializer::<Error>::text(buffered)).ok()
    };
    let cases = [
        (r#"{"required":1,"flag":null}"#, Some(r#"{"required":1}"#)),
        (r#"{"required":1,"list":null}"#, Some(r#"{"required":1}"#)),
        (r#"{"required":1,"map":null}"#, Some(r#"{"required":1}"#)),
        (r#"{"required":1,"zzz":null}"#, Some(r#"{"required":1}"#)),
        (r#"{"required":1,"zzz":[null]}"#, Some(r#"{"required":1}"#)),
        (
            r#"{"required":1,"nested":[{"weight":null}]}"#,
            Some(r#"{"required":1,"nested":[{}]}"#),
        ),
        (
            r#"{"required":1,"variant":{"Struct":{"add":null}}}"#,
            Some(r#"{"required":1,"variant":{"Struct":{}}}"#),
        ),
        (r#"{"required":null}"#, None),
        (r#"{"required":1,"list":[null]}"#, None),
        (r#"{"required":1,"nested":[null]}"#, None),
    ];
    for (json, same_as) in cases {
        let expected = same_as.map(|absent| decode(absent).expect("the absent form decodes"));
        assert_eq!(decode(json), expected, "{json}");
    }
    let kept = decode(r#"{"required":1,"map":{"a":null}}"#).expect("a map keeps a null value");
    assert_eq!(kept.map, BTreeMap::from([("a".to_owned(), None)]));
}

#[test]
fn reg_fld_007_a_whole_number_of_a_json_text_reads_as_an_integer() {
    let decode = |human_readable| {
        move |number: f64| {
            let deserializer =
                BufferedDeserializer::<Error>::new(Buffered::F64(number), human_readable);
            i32::deserialize(deserializer).ok()
        }
    };
    let numbers = [1.0, -0.0, 1.5, 3e9, f64::INFINITY];
    assert_eq!(
        numbers.map(decode(true)),
        [Some(1), Some(0), None, None, None]
    );
    assert_eq!(numbers.map(decode(false)), [None; 5]);
}
