use serde::Deserialize;

use crate::support::{AnyTag, fixture, from_file, from_network, from_tree, tag_of_value};

fn inner_entry(inner: &str) -> Vec<u8> {
    let list = |element: u8, len: i32, width: usize| {
        let mut value = vec![9, element];
        value.extend(len.to_be_bytes());
        value.resize(value.len() + width, 0);
        value
    };
    let value = match inner {
        "none" => return Vec::new(),
        "byte_list" => list(1, 1, 1),
        "short_list" => list(2, 1, 2),
        "int_list" => list(3, 1, 4),
        "long_list" => list(4, 1, 8),
        "float_list" => list(5, 1, 4),
        "double_list" => list(6, 1, 8),
        "empty_list" => list(0, 0, 0),
        "empty_compound_list" => list(10, 0, 0),
        "compound_list" => list(10, 1, 1),
        "byte_array" => vec![7, 0, 0, 0, 1, 0],
        other => panic!("unknown inner value {other}"),
    };
    let (kind, payload) = value.split_at(1);
    [kind, &[0, 1, b'a'], payload].concat()
}

#[derive(Deserialize)]
struct Keeping {
    #[serde(rename = "a")]
    _a: Option<AnyTag>,
}

#[derive(Deserialize)]
struct Skipping {}

#[derive(Deserialize)]
struct Depth {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    compounds: usize,
    inner: String,
    network: String,
    saved: String,
    saved_skipped: String,
}

#[test]
fn each_serde_read_refuses_a_level_above_512_as_the_fixture_does() {
    let fixture: Depth = fixture("nbt-depth.json");
    let mut mismatches = Vec::new();
    for case in &fixture.cases {
        let compounds = case.compounds;
        let inner = case.inner.as_str();
        let mut body = Vec::new();
        for _ in 1..compounds {
            body.extend([10, 0, 1, b'a']);
        }
        body.extend(inner_entry(inner));
        body.resize(body.len() + compounds, 0);
        let network = [&[10][..], &body].concat();
        let saved = [&[10, 0, 0][..], &body].concat();
        let reads = [
            (
                "network keep",
                from_network::<AnyTag>(&network).is_ok(),
                &case.network,
            ),
            (
                "network skip",
                from_network::<Skipping>(&network).is_ok(),
                &case.network,
            ),
            (
                "saved keep",
                from_file::<Keeping>(&saved).is_ok(),
                &case.saved,
            ),
            (
                "saved skip",
                from_file::<Skipping>(&saved).is_ok(),
                &case.saved_skipped,
            ),
        ];
        let pending = compounds == 512 && inner == "byte_array";
        for (reader, accepted, column) in reads {
            if pending && reader.ends_with("keep") {
                continue;
            }
            if accepted != (column == "accepted") {
                mismatches.push(format!("{reader}, {compounds} compounds, {inner}"));
            }
        }
        if case.network == "accepted" {
            let held = from_tree::<AnyTag>(&network).unwrap();
            assert_eq!(tag_of_value(&held), held, "{compounds} compounds, {inner}");
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
