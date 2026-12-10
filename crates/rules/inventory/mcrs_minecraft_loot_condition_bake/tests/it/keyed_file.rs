use mcrs_minecraft_loot_condition_bake::KeyedFile;

#[test]
fn decode_makes_one_entry_per_key_with_the_last_value_at_the_first_position() {
    let cases: [(&str, &[(&str, i64)]); 2] = [
        (
            r#"{"kills": 1, "deaths": 2}"#,
            &[("kills", 1), ("deaths", 2)],
        ),
        (
            r#"{"kills": 1, "deaths": 2, "kills": 6}"#,
            &[("kills", 6), ("deaths", 2)],
        ),
    ];
    for (json, expected) in cases {
        let file: KeyedFile<String, i64> = serde_json::from_str(json).expect("the object decodes");
        let actual: Vec<(&str, i64)> = file
            .0
            .iter()
            .map(|entry| (entry.key.as_str(), entry.value))
            .collect();
        assert_eq!(actual, expected, "{json}");
    }
}
