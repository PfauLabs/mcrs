use std::fs;

use mcrs_minecraft_data_value::{DataValue, DataValueRef};
use mcrs_minecraft_loot_condition_file::{ConditionFile, FloatProviderFile, IntProviderFile};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

fn sorted(json: &str) -> String {
    let value: DataValue = serde_json::from_str(json).expect("the text is JSON");
    render(value.as_ref())
}

fn render(view: DataValueRef<'_>) -> String {
    if let Some(entries) = view.entries() {
        let mut fields: Vec<_> = entries
            .map(|(key, value)| format!("{key:?}:{}", render(value)))
            .collect();
        fields.sort();
        format!("{{{}}}", fields.join(","))
    } else if let Some(items) = view.items() {
        format!("[{}]", items.map(render).collect::<Vec<_>>().join(","))
    } else {
        format!("{view:?}")
    }
}

fn check<T: DeserializeOwned + Serialize>(cases: &[(&str, &str)]) {
    for (read, written) in cases {
        let file: T = serde_json::from_str(read).unwrap_or_else(|error| panic!("{read}: {error}"));
        let text = serde_json::to_string(&file).unwrap_or_else(|error| panic!("{read}: {error}"));
        assert_eq!(sorted(&text), sorted(written), "{read}");
        let tag = to_nbt_tag(&file).unwrap_or_else(|error| panic!("{read}: {error}"));
        let back: T = from_tag(tag.clone()).unwrap_or_else(|error| panic!("{read}: {error}"));
        let rewritten = to_nbt_tag(&back).unwrap_or_else(|error| panic!("{read}: {error}"));
        assert_eq!(rewritten, tag, "{read}");
    }
}

const CONDITIONS: &[(&str, &str)] = &[
    (r#""foo""#, r#""minecraft:foo""#),
    (
        r#"{"type":"inverted","term":"a:b"}"#,
        r#"{"type":"minecraft:inverted","term":"a:b"}"#,
    ),
    (
        r#"{"type":"any_of","terms":["a:b"]}"#,
        r#"{"type":"minecraft:any_of","terms":"a:b"}"#,
    ),
    (
        r##"{"type":"all_of","terms":"#a:b"}"##,
        r##"{"type":"minecraft:all_of","terms":"#a:b"}"##,
    ),
    (
        r#"{"type":"all_of","terms":["a:b",{"type":"killed_by_player"}]}"#,
        r#"{"type":"minecraft:all_of","terms":["a:b",{"type":"minecraft:killed_by_player"}]}"#,
    ),
    (
        r#"{"type":"random_chance","chance":{"type":"constant","value":0.5}}"#,
        r#"{"type":"minecraft:random_chance","chance":0.5}"#,
    ),
    (
        r#"{"type":"random_chance_with_enchanted_bonus","enchantment":"looting",
                "unenchanted_chance":0.25,"enchanted_chance":0.5}"#,
        r#"{"type":"minecraft:random_chance_with_enchanted_bonus",
                "enchantment":"minecraft:looting","unenchanted_chance":0.25,"enchanted_chance":0.5}"#,
    ),
    (
        r#"{"type":"entity_properties","entity":"this"}"#,
        r#"{"type":"minecraft:entity_properties","entity":"this"}"#,
    ),
    (
        r##"{"type":"entity_properties","entity":"attacker","predicate":{
                "entity_type":["zombie"],
                "location":{"position":{"x":{"min":1,"max":1},"y":{}},"biomes":["plains"],
                    "light":{"light":{}},"block":{"blocks":["stone"],"components":{}},
                    "fluid":{"fluids":"#water"}},
                "distance":{"absolute":{"min":2,"max":2},"x":{}},
                "movement":{"speed":{"min":1},"y":{}},
                "effects":{"speed":{"amplifier":{},"duration":{"min":3,"max":3}}},
                "nbt":{"a":1},
                "flags":{"is_on_fire":true},
                "equipment":{"mainhand":{"items":["stick"],"count":{}}},
                "periodic_tick":20,
                "vehicle":{"team":"red"},
                "slots":{"weapon.mainhand":{"items":"#swords"}},
                "components":{"damage":1},
                "predicates":{"custom_data":{"a":1}},
                "entity_tags":{"any_of":["a"]},
                "type_specific/player":{
                    "gamemode":["survival","creative","adventure","spectator"],
                    "level":{},"food":{"level":{}},"stats":[
                        {"type":"mined","stat":"stone","value":{}}],
                    "recipes":{},"advancements":{}},
                "type_specific/raider":{"has_raid":false,"is_captain":true},
                "type_specific/lightning":{"blocks_set_on_fire":{}},
                "type_specific/cube_mob":{"size":{}},
                "type_specific/fishing_hook":{"in_open_water":true},
                "type_specific/sheep":{}}}"##,
        r##"{"type":"minecraft:entity_properties","entity":"attacker","predicate":{
                "minecraft:entity_type":"minecraft:zombie",
                "minecraft:location":{"position":{"x":1.0},"biomes":"minecraft:plains",
                    "light":{},"block":{"blocks":"minecraft:stone"},
                    "fluid":{"fluids":"#minecraft:water"}},
                "minecraft:distance":{"absolute":2.0},
                "minecraft:movement":{"speed":{"min":1.0}},
                "minecraft:effects":{"minecraft:speed":{"duration":3}},
                "minecraft:nbt":"{a:1b}",
                "minecraft:flags":{"is_on_fire":true},
                "minecraft:equipment":{"mainhand":{"items":"minecraft:stick"}},
                "minecraft:periodic_tick":20,
                "minecraft:vehicle":{"minecraft:team":"red"},
                "minecraft:slots":{"weapon.mainhand":{"items":"#minecraft:swords"}},
                "minecraft:components":{"minecraft:damage":1},
                "minecraft:predicates":{"minecraft:custom_data":"{a:1b}"},
                "minecraft:entity_tags":{"any_of":["a"]},
                "minecraft:type_specific/player":{"stats":[
                    {"type":"minecraft:mined","stat":"minecraft:stone"}]},
                "minecraft:type_specific/raider":{"is_captain":true},
                "minecraft:type_specific/lightning":{},
                "minecraft:type_specific/cube_mob":{},
                "minecraft:type_specific/fishing_hook":{"in_open_water":true},
                "minecraft:type_specific/sheep":{}}}"##,
    ),
    (
        r#"{"type":"killed_by_player"}"#,
        r#"{"type":"minecraft:killed_by_player"}"#,
    ),
    (
        r#"{"type":"survives_explosion"}"#,
        r#"{"type":"minecraft:survives_explosion"}"#,
    ),
    (
        r#"{"type":"entity_scores","entity":"this","scores":{
                "a":{"min":1,"max":{"type":"constant","value":2}},"b":3}}"#,
        r#"{"type":"minecraft:entity_scores","entity":"this",
                "scores":{"a":{"min":1,"max":2},"b":3}}"#,
    ),
    (
        r#"{"type":"match_block","blocks":["stone"],"state":{"lit":"true"},"predicates":{}}"#,
        r#"{"type":"minecraft:match_block","blocks":"minecraft:stone","state":{"lit":"true"}}"#,
    ),
    (
        r#"{"type":"match_tool"}"#,
        r#"{"type":"minecraft:match_tool"}"#,
    ),
    (
        r#"{"type":"match_tool","predicate":{"items":["stick"],"count":{"min":2,"max":2},
                "components":{}}}"#,
        r#"{"type":"minecraft:match_tool",
                "predicate":{"items":"minecraft:stick","count":2}}"#,
    ),
    (
        r#"{"type":"table_bonus","enchantment":"fortune","chances":[0.5]}"#,
        r#"{"type":"minecraft:table_bonus","enchantment":"minecraft:fortune","chances":[0.5]}"#,
    ),
    (
        r#"{"type":"damage_source_properties","predicate":{"tags":[],"is_direct":true}}"#,
        r#"{"type":"minecraft:damage_source_properties","predicate":{"is_direct":true}}"#,
    ),
    (
        r##"{"type":"damage_source_properties","predicate":{
                "tags":[{"id":["arrow"],"expected":true},{"id":"#is_fire","expected":false}],
                "direct_entity":{},"source_entity":{"team":"a"}}}"##,
        r##"{"type":"minecraft:damage_source_properties","predicate":{
                "tags":[{"id":"minecraft:arrow","expected":true},
                    {"id":"#minecraft:is_fire","expected":false}],
                "direct_entity":{},"source_entity":{"minecraft:team":"a"}}}"##,
    ),
    (
        r#"{"type":"location_check","offsetX":0,"offsetY":-1,"offsetZ":0,
                "predicate":{"smokey":true,"can_see_sky":false}}"#,
        r#"{"type":"minecraft:location_check","offsetY":-1,
                "predicate":{"smokey":true,"can_see_sky":false}}"#,
    ),
    (
        r#"{"type":"weather_check","raining":true}"#,
        r#"{"type":"minecraft:weather_check","raining":true}"#,
    ),
    (
        r#"{"type":"time_check","clock":"overworld","value":{"type":"constant","value":1}}"#,
        r#"{"type":"minecraft:time_check","clock":"minecraft:overworld","value":1}"#,
    ),
    (
        r#"{"type":"int_value_check","value":1,"test":{"max":2}}"#,
        r#"{"type":"minecraft:int_value_check","value":1,"test":{"max":2}}"#,
    ),
    (
        r#"{"type":"float_value_check","value":"a:b","test":0.5}"#,
        r#"{"type":"minecraft:float_value_check","value":"a:b","test":0.5}"#,
    ),
    (
        r#"{"type":"enchantment_active_check","active":true}"#,
        r#"{"type":"minecraft:enchantment_active_check","active":true}"#,
    ),
    (
        r#"{"type":"environment_attribute_check",
                "attribute":"gameplay/sky_light_level","value":2}"#,
        r#"{"type":"minecraft:environment_attribute_check",
                "attribute":"minecraft:gameplay/sky_light_level","value":2.0}"#,
    ),
];

#[test]
fn each_condition_type_writes_its_form() {
    check::<ConditionFile>(CONDITIONS);
    let refused = r#"{"type":"damage_source_properties","predicate":{"is_direct":1}}"#;
    assert!(serde_json::from_str::<ConditionFile>(refused).is_err());
}

#[test]
fn each_int_provider_type_writes_its_form() {
    let mut cases: Vec<(String, String)> = Vec::new();
    for name in ["abs", "negate"] {
        cases.push(same(name, r#""input":1"#));
    }
    for name in ["sub", "mod", "floor_mod", "div", "floor_div"] {
        cases.push(same(name, r#""left":1,"right":2"#));
    }
    for name in ["add", "mul", "min", "max", "avg"] {
        cases.push(same(name, r#""inputs":[1,2]"#));
        cases.push(form(name, r#""inputs":["a:b"]"#, r#""inputs":"a:b""#));
    }
    cases.push(same("from_float", r#""input":0.5"#));
    cases.push(same("pow", r#""base":1,"exponent":2"#));
    cases.push(same("uniform", r#""min":1,"max":2"#));
    cases.push(form(
        "conditional",
        r#""condition":"a:b","on_true":1,"on_false":{"type":"constant","value":0}"#,
        r#""condition":"a:b","on_true":1"#,
    ));
    cases.push(same(
        "conditional",
        r#""condition":"a:b","on_true":1,"on_false":"a:b""#,
    ));
    cases.push(same(
        "conditional",
        r#""condition":{"type":"minecraft:weather_check","raining":true},"on_true":1"#,
    ));
    cases.push(form(
        "number_dispatcher",
        r#""cases":[{"condition":"a:b","value":1}],"default":0"#,
        r#""cases":[{"condition":"a:b","value":1}]"#,
    ));
    cases.push(same(
        "weighted_list",
        r#""distribution":[{"data":1,"weight":2}]"#,
    ));
    cases.push(same(
        "storage",
        r#""storage":"a:b","path":"c.d[0]","fallback":1"#,
    ));
    cases.push(form(
        "storage",
        r#""storage":"a:b","path":"c","fallback":0"#,
        r#""storage":"a:b","path":"c""#,
    ));
    cases.push(same("binomial", r#""n":1,"p":0.5"#));
    cases.push(form(
        "score",
        r#""target":{"type":"context","target":"this"},"score":"a""#,
        r#""target":"this","score":"a""#,
    ));
    cases.push(form(
        "score",
        r#""target":{"type":"fixed","name":"x"},"score":"a","fallback":0"#,
        r#""target":{"type":"minecraft:fixed","name":"x"},"score":"a""#,
    ));
    let mut cases: Vec<(&str, &str)> = cases
        .iter()
        .map(|(read, written)| (read.as_str(), written.as_str()))
        .collect();
    cases.push((r#"{"type":"constant","value":3}"#, "3"));
    cases.push((r#""a""#, r#""minecraft:a""#));
    check::<IntProviderFile>(&cases);
}

#[test]
fn each_float_provider_type_writes_its_form() {
    let mut cases: Vec<(String, String)> = Vec::new();
    for name in [
        "abs", "negate", "floor", "ceil", "round", "truncate", "sqrt", "sin", "cos",
    ] {
        cases.push(same(name, r#""input":0.5"#));
    }
    for name in ["sub", "mod", "div"] {
        cases.push(same(name, r#""left":0.5,"right":1.5"#));
    }
    for name in ["add", "mul", "min", "max", "avg", "length"] {
        cases.push(same(name, r#""inputs":[0.5,1.5]"#));
        cases.push(form(name, r#""inputs":["a:b"]"#, r#""inputs":"a:b""#));
    }
    cases.push(same("from_int", r#""input":1"#));
    cases.push(same("pow", r#""base":0.5,"exponent":1.5"#));
    cases.push(same("uniform", r#""min":0.5,"max":1.5"#));
    cases.push(form(
        "conditional",
        r#""condition":"a:b","on_true":0.5,"on_false":{"type":"constant","value":0}"#,
        r#""condition":"a:b","on_true":0.5"#,
    ));
    cases.push(form(
        "number_dispatcher",
        r#""cases":[{"condition":"a:b","value":0.5}],"default":0.0"#,
        r#""cases":[{"condition":"a:b","value":0.5}]"#,
    ));
    cases.push(same(
        "weighted_list",
        r#""distribution":[{"data":0.5,"weight":2}]"#,
    ));
    cases.push(same(
        "storage",
        r#""storage":"a:b","path":"c","fallback":0.5"#,
    ));
    cases.push(same("enchantment_level", r#""amount":0.5"#));
    cases.push(same(
        "environment_attribute",
        r#""attribute":"minecraft:gameplay/sky_light_level""#,
    ));
    let mut cases: Vec<(&str, &str)> = cases
        .iter()
        .map(|(read, written)| (read.as_str(), written.as_str()))
        .collect();
    cases.push((r#"{"type":"constant","value":0.5}"#, "0.5"));
    cases.push((r#""a""#, r#""minecraft:a""#));
    check::<FloatProviderFile>(&cases);
}

fn form(name: &str, read: &str, written: &str) -> (String, String) {
    (
        format!(r#"{{"type":"{name}",{read}}}"#),
        format!(r#"{{"type":"minecraft:{name}",{written}}}"#),
    )
}

fn same(name: &str, fields: &str) -> (String, String) {
    form(name, fields, fields)
}

fn requirements<'a>(view: DataValueRef<'a>, out: &mut Vec<DataValueRef<'a>>) {
    if let Some(entries) = view.entries() {
        for (key, value) in entries {
            if key == "requirements" {
                out.push(value);
            } else {
                requirements(value, out);
            }
        }
    } else if let Some(items) = view.items() {
        for item in items {
            requirements(item, out);
        }
    }
}

#[test]
fn each_vanilla_requirement_reads_back_from_nbt() {
    let directory = mcrs_minecraft_client_jar::vanilla_dir()
        .expect("the vanilla data pack is installed")
        .join("enchantment");
    let mut checked = 0;
    for entry in fs::read_dir(directory).expect("the pack has enchantments") {
        let path = entry.expect("the directory lists its entries").path();
        let text = fs::read_to_string(&path).expect("the file is readable");
        let enchantment: DataValue = serde_json::from_str(&text).expect("the file is JSON");
        let mut found = Vec::new();
        requirements(enchantment.as_ref(), &mut found);
        for requirement in found {
            let file = ConditionFile::deserialize(requirement.into_deserializer())
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let tag = to_nbt_tag(&file).expect("the condition writes as NBT");
            let back: ConditionFile = from_tag(tag).expect("the written condition reads");
            assert_eq!(back, file, "{}", path.display());
            checked += 1;
        }
    }
    assert!(checked > 0);
}
