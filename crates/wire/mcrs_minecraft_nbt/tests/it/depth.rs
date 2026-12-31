use serde::Deserialize;

use crate::support::{
    fixture, forward, read_file, read_network, reads_network_compound, skip_file,
};

fn list(element: u8, len: i32, payload: &[u8]) -> Vec<u8> {
    [&[9, element][..], &len.to_be_bytes(), payload].concat()
}

fn inner_entry(inner: &str) -> Vec<u8> {
    let value = match inner {
        "none" => return Vec::new(),
        "byte_list" => list(1, 1, &[0; 1]),
        "short_list" => list(2, 1, &[0; 2]),
        "int_list" => list(3, 1, &[0; 4]),
        "long_list" => list(4, 1, &[0; 8]),
        "float_list" => list(5, 1, &[0; 4]),
        "double_list" => list(6, 1, &[0; 8]),
        "empty_list" => list(0, 0, &[]),
        "empty_compound_list" => list(10, 0, &[]),
        "compound_list" => list(10, 1, &[0]),
        "byte_array" => vec![7, 0, 0, 0, 1, 0],
        other => panic!("unknown inner value {other}"),
    };
    let (kind, payload) = value.split_at(1);
    [kind, &[0, 1, b'a'], payload].concat()
}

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
fn each_reader_refuses_a_level_above_512_as_the_fixture_does() {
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
                read_network(&network).is_ok(),
                &case.network,
            ),
            (
                "network compound keep",
                reads_network_compound(&network),
                &case.network,
            ),
            (
                "network forward",
                forward(&network).is_some(),
                &case.network,
            ),
            ("saved keep", read_file(&saved).is_ok(), &case.saved),
            (
                "saved skip",
                skip_file(&saved) == Some(0),
                &case.saved_skipped,
            ),
        ];
        for (reader, accepted, column) in reads {
            if accepted != (column == "accepted") {
                mismatches.push(format!("{reader}, {compounds} compounds, {inner}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
