#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a build script fails the build on a version file it cannot read"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "a build script reads the variables cargo sets for it"
)]
#![expect(
    clippy::disallowed_types,
    reason = "the fields are written as they come, so the struct literal checks them"
)]

use std::path::Path;

use serde_json::Value;

const WORKSPACE_ROOT: &str = match option_env!("MCRS_WORKSPACE_ROOT") {
    Some(root) => root,
    None => concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.."),
};

fn version_file() -> String {
    format!("{WORKSPACE_ROOT}/assets/minecraft/version.json")
}

fn literal(name: &str, value: &Value) -> String {
    let Value::Object(fields) = value else {
        panic!("{}: {name} is not an object", version_file());
    };
    let fields: String = fields
        .iter()
        .map(|(key, value)| {
            let value = match value {
                Value::String(text) => format!("{text:?}"),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                Value::Object(_) => literal(&type_name(key), value),
                _ => panic!("{}: {key} holds no field value", version_file()),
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
    let value: Value = serde_json::from_str(&text).expect("the version file is JSON");
    let out = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(
        Path::new(&out).join("version.rs"),
        literal("Version", &value),
    )
    .expect("OUT_DIR is writable");
}
