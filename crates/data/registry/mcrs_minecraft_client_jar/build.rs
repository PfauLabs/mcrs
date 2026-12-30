#![expect(
    clippy::expect_used,
    reason = "a build script fails the build on a descriptor it cannot read"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "a build script reads the variables cargo sets for it"
)]

use std::path::Path;

use serde::Deserialize;

const DESCRIPTOR: &str = "src/release.json";
const INDEX_OBJECTS: &str = "src/index_objects.json";
const BEDROCK_OBJECTS: &str = "src/bedrock_objects.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    url: String,
    sha1: String,
    size: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    id: String,
    jar: Artifact,
    directory: Artifact,
    data: Artifact,
    json: Artifact,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssetObject {
    path: String,
    sha1: String,
    size: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BedrockList {
    tag: String,
    files: Vec<AssetObject>,
}

fn rows(objects: &[AssetObject]) -> String {
    let rows: Vec<String> = objects
        .iter()
        .map(|object| {
            format!(
                "AssetObject {{ path: {:?}, sha1: {:?}, size: {} }}",
                object.path, object.sha1, object.size
            )
        })
        .collect();
    format!("[{}]", rows.join(", "))
}

fn artifact(artifact: &Artifact) -> String {
    format!(
        "Artifact {{ url: {:?}, sha1: {:?}, size: {} }}",
        artifact.url, artifact.sha1, artifact.size
    )
}

fn main() {
    println!("cargo::rerun-if-changed={DESCRIPTOR}");
    let text = std::fs::read_to_string(DESCRIPTOR).expect("the release descriptor reads");
    let release: Release =
        serde_json::from_str(&text).expect("the release descriptor is a client jar descriptor");
    let out = std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR");
    let code = format!(
        "Release {{ id: {:?}, jar: {}, directory: {}, data: {}, json: {}, font_hint: \"\" }}",
        release.id,
        artifact(&release.jar),
        artifact(&release.directory),
        artifact(&release.data),
        artifact(&release.json),
    );
    std::fs::write(Path::new(&out).join("release.rs"), code).expect("OUT_DIR is writable");

    println!("cargo::rerun-if-changed={INDEX_OBJECTS}");
    let text = std::fs::read_to_string(INDEX_OBJECTS).expect("the index object list reads");
    let objects: Vec<AssetObject> =
        serde_json::from_str(&text).expect("the index object list is a list of asset objects");
    std::fs::write(Path::new(&out).join("index_objects.rs"), rows(&objects))
        .expect("OUT_DIR is writable");

    println!("cargo::rerun-if-changed={BEDROCK_OBJECTS}");
    let text = std::fs::read_to_string(BEDROCK_OBJECTS).expect("the Bedrock file list reads");
    let list: BedrockList =
        serde_json::from_str(&text).expect("the Bedrock file list is a tag and asset objects");
    std::fs::write(
        Path::new(&out).join("bedrock_objects.rs"),
        rows(&list.files),
    )
    .expect("OUT_DIR is writable");
    let pack = format!(
        "https://raw.githubusercontent.com/Mojang/bedrock-samples/{}/resource_pack",
        list.tag
    );
    std::fs::write(Path::new(&out).join("bedrock_pack.rs"), format!("{pack:?}"))
        .expect("OUT_DIR is writable");
}
