use std::fmt::Debug;

use mcrs_minecraft_item::dialog::DialogRef;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_predicate::EntityPredicate;
use mcrs_minecraft_registries::Named;
use serde::de::DeserializeOwned;

fn assert_same<T: DeserializeOwned + PartialEq + Debug>(snbt: &str, json: &str) {
    let compound = mcrs_minecraft_snbt::parse_compound(snbt).unwrap();
    let from_nbt: T =
        from_tag(NbtTag::Compound(compound)).unwrap_or_else(|error| panic!("{snbt}: {error}"));
    let from_json: T = serde_json::from_str(json).unwrap();
    assert_eq!(from_nbt, from_json, "{snbt}");
}

#[test]
fn a_value_of_several_forms_reads_from_nbt_as_from_json() {
    type Check = fn(&str, &str);
    let cases: [(Check, &str, &str); 4] = [
        (
            assert_same::<DialogRef<Named>>,
            r#"{type:"minecraft:notice",title:"a",pause:0b,body:{type:"minecraft:item",item:{id:"minecraft:stone"},show_decorations:0b}}"#,
            r#"{"type":"minecraft:notice","title":"a","pause":false,"body":{"type":"minecraft:item","item":{"id":"minecraft:stone"},"show_decorations":false}}"#,
        ),
        (
            assert_same::<DialogRef<Named>>,
            r#"{type:"minecraft:notice",title:"a",pause:0b,body:[{type:"minecraft:item",item:{id:"minecraft:stone"},show_decorations:0b}],inputs:[{type:"minecraft:single_option",key:"k",label:"l",options:[{id:"a",initial:0b},"b"]}]}"#,
            r#"{"type":"minecraft:notice","title":"a","pause":false,"body":[{"type":"minecraft:item","item":{"id":"minecraft:stone"},"show_decorations":false}],"inputs":[{"type":"minecraft:single_option","key":"k","label":"l","options":[{"id":"a","initial":false},"b"]}]}"#,
        ),
        (
            assert_same::<DialogRef<Named>>,
            r#"{type:"minecraft:notice",title:"a",inputs:[{type:"minecraft:single_option",key:"k",label:"l",options:[{id:"a"}]}]}"#,
            r#"{"type":"minecraft:notice","title":"a","external_title":null,"inputs":[{"type":"minecraft:single_option","key":"k","label":"l","options":[{"id":"a","initial":null}]}]}"#,
        ),
        (
            assert_same::<EntityPredicate<Named>>,
            r#"{"type_specific/player":{advancements:{"minecraft:story/root":1b,"minecraft:story/mine_stone":{get_stone:0b}}}}"#,
            r#"{"type_specific/player":{"advancements":{"minecraft:story/root":true,"minecraft:story/mine_stone":{"get_stone":false}}}}"#,
        ),
    ];
    for (check, snbt, json) in cases {
        check(snbt, json);
    }
}
