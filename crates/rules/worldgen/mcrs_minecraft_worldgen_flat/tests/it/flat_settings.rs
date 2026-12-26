use crate::support::{fixture_dir, fixture_settings};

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
        assert!(fixture_settings("valid", "fgen", name).is_some(), "{name}");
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
        let file = fixture_dir("invalid", "fbad").join(format!("{name}.json"));
        assert!(file.is_file(), "{name} has no fixture");
        let read = fixture_settings("invalid", "fbad", name);
        assert_eq!(read.is_some(), decodes, "{name}");
    }
}

#[test]
fn a_missing_or_unknown_biome_is_plains() {
    let plains = fixture_settings("valid", "fgen", "nobiome")
        .expect("nobiome decodes")
        .biome;
    let unknown = fixture_settings("valid", "fgen", "badbiome")
        .expect("badbiome decodes")
        .biome;
    let desert = fixture_settings("valid", "fgen", "layers")
        .expect("layers decodes")
        .biome;
    assert_eq!(plains, unknown, "both fall back to plains");
    assert_ne!(plains, desert, "a named biome is kept");
}
