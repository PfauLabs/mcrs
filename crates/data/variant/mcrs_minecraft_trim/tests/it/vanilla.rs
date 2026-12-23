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
