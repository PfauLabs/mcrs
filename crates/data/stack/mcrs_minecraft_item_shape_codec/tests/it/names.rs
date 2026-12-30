use mcrs_minecraft_item_shape_codec::{ComponentPatchFile, ItemPredicateFile};

#[test]
fn a_decode_refuses_an_unknown_static_name_and_takes_an_unknown_data_pack_name() {
    let predicates = [
        (r#"{"items": "mcrs:nope"}"#, false),
        (
            r#"{"components": {"minecraft:potion_contents": "minecraft:nope"}}"#,
            false,
        ),
        (r##"{"items": "#mcrs:nope"}"##, true),
        (
            r#"{"components": {"minecraft:enchantments": {"mcrs:nope": 1}}}"#,
            true,
        ),
    ];
    let patches = [
        (r#"{"minecraft:potion_contents": "minecraft:nope"}"#, false),
        (r#"{"minecraft:enchantments": {"mcrs:nope": 1}}"#, true),
    ];
    let read = predicates
        .map(|(json, _)| {
            (
                json,
                serde_json::from_str::<ItemPredicateFile>(json).is_ok(),
            )
        })
        .into_iter()
        .chain(patches.map(|(json, _)| {
            (
                json,
                serde_json::from_str::<ComponentPatchFile>(json).is_ok(),
            )
        }))
        .collect::<Vec<_>>();
    let expected = predicates.into_iter().chain(patches).collect::<Vec<_>>();
    assert_eq!(read, expected);
}
