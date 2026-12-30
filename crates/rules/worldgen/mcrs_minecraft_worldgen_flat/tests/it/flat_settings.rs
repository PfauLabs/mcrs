use mcrs_minecraft_registries::Named;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, FlatChunkGenerator};
use mcrs_minecraft_world_preset::{FlatLayers, FlatSettings};

use crate::support::{fixture_dir, fixture_generator};

#[test]
fn each_flat_settings_fixture_decodes_or_fails_as_the_spec_states() {
    let mut valid: Vec<String> = std::fs::read_dir(fixture_dir("valid", "fgen"))
        .expect("the valid pack has dimensions")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let text = std::fs::read_to_string(&path).ok()?;
            text.contains("\"minecraft:flat\"")
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    valid.sort();
    assert!(!valid.is_empty(), "the valid pack holds flat dimensions");
    for name in &valid {
        assert!(fixture_generator("valid", "fgen", name).is_some(), "{name}");
    }
    let invalid = [
        ("negative", false),
        ("no_layers", false),
        ("no_settings", false),
        ("properties", false),
        ("sum_over", false),
        ("unknown_block", false),
        ("sum_max", true),
    ];
    for (name, decodes) in invalid {
        let file = fixture_dir("invalid", "fbad").join(format!("{name}.json"));
        assert!(file.is_file(), "{name} has no fixture");
        let read = fixture_generator("invalid", "fbad", name);
        assert_eq!(read.is_some(), decodes, "{name}");
    }
}

#[test]
fn a_flat_field_that_is_absent_or_does_not_decode_is_the_default() {
    let plains = || FlatSettings {
        layers: FlatLayers::default(),
        biome: "minecraft:plains".parse().expect("a biome key"),
        features: false,
        lakes: false,
        structure_overrides: None,
    };
    let rows = [
        ("no field", r#"{ "layers": [] }"#, Some(plains())),
        (
            "each default",
            r#"{ "layers": [], "biome": "minecraft:plains", "features": false, "lakes": false }"#,
            Some(plains()),
        ),
        (
            "a biome that is a number",
            r#"{ "layers": [], "biome": 5 }"#,
            Some(plains()),
        ),
        (
            "structure overrides that are a number",
            r#"{ "layers": [], "structure_overrides": 5 }"#,
            Some(plains()),
        ),
        (
            "lakes that are a string",
            r#"{ "layers": [], "lakes": "yes" }"#,
            None,
        ),
    ];
    for (name, settings, wanted) in rows {
        let generator = format!(r#"{{ "type": "minecraft:flat", "settings": {settings} }}"#);
        let read = serde_json::from_str::<ChunkGenerator<Named>>(&generator).ok();
        let wanted = wanted.map(|settings| ChunkGenerator::Flat(FlatChunkGenerator { settings }));
        assert_eq!(read, wanted, "{name}");
    }
}
