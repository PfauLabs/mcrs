use mcrs_minecraft_client_jar::assert_vanilla_round_trip;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_trim::TrimMaterial;
use mcrs_minecraft_trim::TrimPattern;

#[test]
fn every_vanilla_trim_file_writes_back_as_read() {
    assert_vanilla_round_trip::<TrimMaterial<Named>>("trim_material")
        .expect("the vanilla files round-trip");
    assert_vanilla_round_trip::<TrimPattern<Named>>("trim_pattern")
        .expect("the vanilla files round-trip");
}

#[test]
fn a_trim_pattern_without_decal_reads_as_no_decal_and_writes_it() {
    let json = r#"{"asset_id":"minecraft:coast","description":"Coast"}"#;
    let pattern: TrimPattern<Named> = serde_json::from_str(json).unwrap();
    assert!(!pattern.decal, "an absent decal reads as false");
    assert_eq!(
        serde_json::to_string(&pattern).unwrap(),
        r#"{"asset_id":"minecraft:coast","decal":false,"description":"Coast"}"#
    );
}
