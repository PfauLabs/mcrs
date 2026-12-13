use mcrs_minecraft_entity::spawn_condition::SpawnSelector;
use mcrs_minecraft_registries::Named;

#[test]
fn selectors_write_back_as_read() {
    let cases = [
        r#"{"priority":0}"#,
        r##"{"condition":{"type":"minecraft:structure","structures":"#minecraft:cats_spawn_as_black"},"priority":1}"##,
    ];
    for json in cases {
        let written: SpawnSelector<Named> = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&written).unwrap(), json);
    }
}
