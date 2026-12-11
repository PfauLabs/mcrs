use mcrs_minecraft_worldgen_flat::FlatSettings;

use crate::support::{fixture_dir, fixture_settings};

fn settings(pack: &str, namespace: &str, name: &str) -> Option<FlatSettings> {
    fixture_settings(pack, namespace, name)?.ok()
}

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
        assert!(settings("valid", "fgen", name).is_some(), "{name}");
    }
    let invalid = [
        ("negative", false),
        ("no_layers", false),
        ("properties", false),
        ("sum_over", false),
        ("unknown_block", false),
        ("sum_max", true),
    ];
    for (name, decodes) in invalid {
        let read = fixture_settings("invalid", "fbad", name).expect("the fixture has a generator");
        assert_eq!(read.is_ok(), decodes, "{name}");
    }
}

#[test]
fn a_missing_or_unknown_biome_is_plains() {
    let plains = settings("valid", "fgen", "nobiome")
        .expect("nobiome decodes")
        .biome;
    let unknown = settings("valid", "fgen", "badbiome")
        .expect("badbiome decodes")
        .biome;
    let desert = settings("valid", "fgen", "layers")
        .expect("layers decodes")
        .biome;
    assert_eq!(plains, unknown, "both fall back to plains");
    assert_ne!(plains, desert, "a named biome is kept");
}
