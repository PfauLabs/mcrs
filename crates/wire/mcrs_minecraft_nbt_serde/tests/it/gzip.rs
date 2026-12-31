use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::support::{
    Fault, IntArray, file_bytes, from_gzip, gzip_of, gzip_of_tree, hex, tree_from_gzip,
};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Saved {
    name: String,
    ids: IntArray,
}

const SAVED: &str = "0a00000800046e616d65000268690b0003696473000000010000000700";

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut out)
        .unwrap();
    out
}

#[test]
fn a_gzip_file_is_the_gzip_of_the_file_bytes() {
    let value = Saved {
        name: "hi".to_owned(),
        ids: IntArray(vec![7]),
    };
    let bytes = hex(SAVED);
    assert_eq!(file_bytes(&value), Ok(bytes.clone()));
    assert_eq!(gunzip(&gzip_of(&value)), bytes);
    assert_eq!(from_gzip::<Saved>(&gzip(&bytes)), Ok(value));

    let tree = tree_from_gzip(&gzip(&bytes)).unwrap();
    assert_eq!(gunzip(&gzip_of_tree(&tree)), bytes);
}

#[test]
fn a_damaged_gzip_file_is_an_error() {
    let whole = gzip(&hex(SAVED));
    for damaged in [&whole[..whole.len() / 2], &hex(SAVED)[..], &[]] {
        let read = from_gzip::<Saved>(damaged).map_err(|error| error.fault);
        assert_eq!(read.err(), Some(Fault::Truncated));
        let tree = tree_from_gzip(damaged).map_err(|error| error.fault);
        assert_eq!(tree.err(), Some(Fault::Truncated));
    }
}
