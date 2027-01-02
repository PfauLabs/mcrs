#![expect(
    clippy::expect_used,
    reason = "a build script fails the build on a version file it cannot read"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "a build script reads the variables cargo sets for it"
)]

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
enum Field {
    Text(String),
    Flag(bool),
    Number(i64),
    Struct(BTreeMap<String, Field>),
}

const WORKSPACE_ROOT: &str = "../../../..";

fn version_file() -> String {
    format!("{WORKSPACE_ROOT}/assets/minecraft/version.json")
}

fn literal(name: &str, fields: &BTreeMap<String, Field>) -> String {
    let fields: String = fields
        .iter()
        .map(|(key, value)| {
            let value = match value {
                Field::Text(text) => format!("{text:?}"),
                Field::Flag(flag) => flag.to_string(),
                Field::Number(number) => number.to_string(),
                Field::Struct(fields) => literal(&type_name(key), fields),
            };
            format!("{key}: {value}, ")
        })
        .collect();
    format!("{name} {{ {fields}}}")
}

fn type_name(key: &str) -> String {
    key.split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect()
}

fn main() {
    let version_file = version_file();
    println!("cargo::rerun-if-changed={version_file}");
    let text = std::fs::read_to_string(&version_file).expect("the version file reads");
    let fields: BTreeMap<String, Field> =
        serde_json::from_str(&text).expect("the version file holds fields of known kinds");
    let out = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(
        Path::new(&out).join("version.rs"),
        literal("Version", &fields),
    )
    .expect("OUT_DIR is writable");
}
