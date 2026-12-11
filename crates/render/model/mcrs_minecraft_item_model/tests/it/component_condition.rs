use mcrs_minecraft_item_model::item_model_asset::ClientItem;

fn item(fields: &str) -> String {
    format!(
        r#"{{"model": {{"type": "minecraft:condition", "property": "minecraft:component", {fields}, "on_true": {{"type": "minecraft:empty"}}, "on_false": {{"type": "minecraft:empty"}}}}}}"#
    )
}

#[test]
fn a_component_condition_reads_its_value_through_the_predicate_type() {
    let rows = [
        (
            r#""predicate": "minecraft:damage", "value": {"durability": {"min": 1}}"#,
            true,
        ),
        (
            r#""value": {"durability": {"min": 1}}, "predicate": "minecraft:damage""#,
            true,
        ),
        (
            r#""predicate": "minecraft:enchantments", "value": [{"enchantments": "minecraft:sharpness", "levels": 2}]"#,
            true,
        ),
        (
            r#""predicate": "minecraft:damage", "value": {"durability": "one"}"#,
            false,
        ),
        (
            r#""predicate": "minecraft:enchantments", "value": [{"levels": "two"}]"#,
            false,
        ),
        (r#""predicate": "minecraft:damage""#, false),
        (r#""predicate": "minecraft:unknown", "value": {}"#, false),
    ];
    for (fields, loads) in rows {
        let loaded = ClientItem::parse(item(fields).as_bytes());
        assert_eq!(loaded.is_ok(), loads, "{fields}: {:?}", loaded.err());
    }
}
