use std::fs;

use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_item_stack_fixtures::ReportNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_resource::ResourceLocation;
use serde::Deserialize;
use serde::Deserializer;
use serde::de::DeserializeSeed;

use crate::shaped;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Read {
    Accepted,
    Refused,
}

impl Read {
    fn of<T, E>(result: &Result<T, E>) -> Self {
        if result.is_ok() {
            Self::Accepted
        } else {
            Self::Refused
        }
    }
}

struct Row {
    kind: String,
    saved: String,
    json: Read,
    nbt: Read,
}

fn row(kind: &str, saved: &str, expected: Read) -> Row {
    Row {
        kind: kind.to_owned(),
        saved: saved.to_owned(),
        json: expected,
        nbt: expected,
    }
}

fn number_for_boolean(kind: &str, saved: &str) -> Row {
    Row {
        json: Read::Refused,
        ..row(kind, saved, Read::Accepted)
    }
}

fn names() -> &'static ReportNames {
    report_names().expect("the report names load")
}

fn location(kind: &str) -> ResourceLocation<'_> {
    ResourceLocation::read(kind).expect("the type name is valid")
}

fn component(kind: &str) -> ComponentType {
    let location = location(kind);
    let kind = DataComponentType::ALL
        .iter()
        .find(|kind| kind.location() == location)
        .unwrap_or_else(|| panic!("{location} is a component type"));
    ComponentType(kind.id().number())
}

fn seed<'de, D: Deserializer<'de>>(kind: &str, saved: D) -> Read {
    let mut value = Vec::new();
    let seed = SavedSeed::new(SHAPES, component(kind), names(), &mut value)
        .unwrap_or_else(|| panic!("{kind} has a saved seed"));
    Read::of(&seed.deserialize(saved))
}

#[derive(Deserialize)]
struct Refused {
    #[serde(rename = "type")]
    kind: String,
    input: String,
}

#[derive(Deserialize)]
struct SampleFile {
    refused: Vec<Refused>,
}

fn refused_fixture() -> Vec<Refused> {
    let path = std::fs::canonicalize("../../../..")
        .unwrap()
        .join("docs/spec/fixtures/item-component-samples.json");
    let text = fs::read_to_string(path).expect("the samples fixture exists");
    let file: SampleFile = serde_json::from_str(&text).expect("the fixture has its schema");
    file.refused
}

fn refusals(sources: Vec<(String, String, NbtTag)>) -> Vec<String> {
    assert!(!sources.is_empty(), "the sources hold values");
    sources
        .into_iter()
        .filter_map(|(source, name, tag)| {
            let mut bytes = Vec::new();
            read_saved_bytes(component(&name), &tag, names(), &mut bytes)
                .err()
                .map(|error| format!("{source} {name}: {error:?}"))
        })
        .collect()
}

#[test]
fn the_seed_reads_each_recorded_value() {
    let mut sources = shaped::golden_sources();
    sources.extend(shaped::plain_sources());
    let refusals = refusals(sources);
    assert!(refusals.is_empty(), "{refusals:#?}");
}

fn shaped_rows() -> Vec<Row> {
    use Read::{Accepted, Refused};
    vec![
        row("minecraft:block_state", r#"{"a":"1","b":"2"}"#, Accepted),
        row("minecraft:block_state", r#"{"b":"2","a":"1"}"#, Accepted),
        row("minecraft:block_state", r#"{"a":"1","a":"2"}"#, Accepted),
        row("minecraft:block_state", r#"{"level":1}"#, Refused),
        row("minecraft:block_state", r#"{"level":true}"#, Refused),
        row("minecraft:block_state", r#"["a"]"#, Refused),
        row("minecraft:custom_model_data", "{}", Accepted),
        row(
            "minecraft:custom_model_data",
            r#"{"floats":[1.5],"flags":[true],"strings":["a"],"colors":[16711680,[1.0,0.0,0.5]]}"#,
            Accepted,
        ),
        row(
            "minecraft:custom_model_data",
            r#"{"colors":[[1.0,0.0]]}"#,
            Refused,
        ),
        row(
            "minecraft:custom_model_data",
            r#"{"floats":["a"]}"#,
            Refused,
        ),
        number_for_boolean("minecraft:custom_model_data", r#"{"flags":[2]}"#),
        row(
            "minecraft:firework_explosion",
            r#"{"shape":"star","colors":[1,2],"fade_colors":[3],"has_trail":true,"has_twinkle":false}"#,
            Accepted,
        ),
        row(
            "minecraft:firework_explosion",
            r#"{"shape":"small_ball"}"#,
            Accepted,
        ),
        row(
            "minecraft:firework_explosion",
            r#"{"shape":"no_such_shape"}"#,
            Refused,
        ),
        row("minecraft:firework_explosion", "{}", Refused),
    ]
}

fn number_rows() -> Vec<Row> {
    use Read::{Accepted, Refused};
    vec![
        row("minecraft:compostable", r#"{"layers":"Foo"}"#, Refused),
        row("minecraft:compostable", r#"{"layers":5.0}"#, Accepted),
        row(
            "minecraft:cooking_fuel",
            r#"{"burn_time":5,"speed_multiplier":-1}"#,
            Accepted,
        ),
        row(
            "minecraft:mob_visibility",
            r#"{"targeting_entity_types":"zombie","visibility":0.0}"#,
            Accepted,
        ),
    ]
}

fn negative_zero(kind: &str, saved: &str) -> Row {
    Row {
        json: Read::Refused,
        ..row(kind, saved, Read::Accepted)
    }
}

fn stones_in_257_slots(slot: impl Fn(usize) -> usize) -> String {
    let entries: Vec<String> = (0..257)
        .map(|index| format!(r#"{{"slot":{},"item":"minecraft:stone"}}"#, slot(index)))
        .collect();
    format!("[{}]", entries.join(","))
}

fn record_rows() -> Vec<Row> {
    use Read::{Accepted, Refused};
    vec![
        row(
            "minecraft:use_effects",
            r#"{"speed_multiplier":1.5}"#,
            Refused,
        ),
        negative_zero("minecraft:use_effects", r#"{"speed_multiplier":-0.0}"#),
        row(
            "minecraft:food",
            r#"{"nutrition":-1,"saturation":0.6}"#,
            Refused,
        ),
        row(
            "minecraft:weapon",
            r#"{"item_damage_per_attack":-1}"#,
            Refused,
        ),
        negative_zero(
            "minecraft:weapon",
            r#"{"disable_blocking_for_seconds":-0.0}"#,
        ),
        row(
            "minecraft:weapon",
            r#"{"disable_blocking_for_seconds":1e40}"#,
            Refused,
        ),
        row(
            "minecraft:tooltip_display",
            r#"{"hidden_components":["minecraft:nope"]}"#,
            Refused,
        ),
        row(
            "minecraft:tooltip_display",
            r#"{"hidden_components":["nope"]}"#,
            Refused,
        ),
        row("minecraft:use_cooldown", r#"{"seconds":-0.0}"#, Refused),
        row("minecraft:attack_range", r#"{"mob_factor":2.5}"#, Refused),
        row("minecraft:attack_range", r#"{"min_reach":65}"#, Refused),
        negative_zero("minecraft:attack_range", r#"{"min_reach":-0.0}"#),
        negative_zero("minecraft:attack_range", r#"{"mob_factor":-0.0}"#),
        row(
            "minecraft:written_book_content",
            r#"{"title":"T","author":"me","generation":4}"#,
            Refused,
        ),
        row("minecraft:profile", r#"{"name":"has space"}"#, Refused),
        row(
            "minecraft:profile",
            &format!(
                r#"{{"name":"Notch","properties":[{{"name":"{}","value":"b"}}]}}"#,
                "n".repeat(65)
            ),
            Refused,
        ),
        row(
            "minecraft:lodestone_tracker",
            r#"{"target":{"dimension":"minecraft:overworld","pos":[1,2]}}"#,
            Refused,
        ),
        row(
            "minecraft:container",
            r#"[{"slot":256,"item":"minecraft:stone"}]"#,
            Refused,
        ),
        row(
            "minecraft:container",
            r#"[{"slot":1,"item":"minecraft:air"}]"#,
            Refused,
        ),
        row("minecraft:container", r#"[{"slot":1}]"#, Refused),
        row(
            "minecraft:container",
            &stones_in_257_slots(|index| index % 256),
            Refused,
        ),
        row(
            "minecraft:container",
            &stones_in_257_slots(|index| if index == 5 { 300 } else { index % 256 }),
            Refused,
        ),
        row(
            "minecraft:charged_projectiles",
            &format!("[{}]", vec![r#""minecraft:arrow""#; 1025].join(",")),
            Refused,
        ),
        row(
            "minecraft:bundle_contents",
            r#"[{"id":"minecraft:stone","count":0}]"#,
            Refused,
        ),
        row(
            "minecraft:pot_decorations",
            r#"{"top":"minecraft:stone"}"#,
            Accepted,
        ),
        row("minecraft:use_remainder", r#""minecraft:stone""#, Accepted),
    ]
}

fn holder_rows() -> Vec<Row> {
    use Read::{Accepted, Refused};
    let death_effect = |effect: &str| format!(r#"{{"death_effects":[{effect}]}}"#);
    let instrument = |use_duration: &str, range: &str, durability_damage: &str| {
        format!(
            r#"{{"sound_event":"minecraft:entity.item.break","use_duration":{use_duration},"range":{range},"durability_damage":{durability_damage},"description":"x"}}"#
        )
    };
    let mut rows: Vec<Row> = [
        (
            r#"{"type":"minecraft:apply_effects","effects":[],"probability":1.5}"#,
            Refused,
        ),
        (
            r#"{"type":"minecraft:teleport_randomly","diameter":0.0}"#,
            Refused,
        ),
        (
            r#"{"type":"minecraft:teleport_randomly","diameter":-0.0}"#,
            Refused,
        ),
        (r#"{"type":"minecraft:nope"}"#, Refused),
        (
            r#"{"type":"minecraft:teleport_randomly","extra":1}"#,
            Accepted,
        ),
        (
            r#"{"type":"minecraft:clear_all_effects","extra":1}"#,
            Accepted,
        ),
    ]
    .into_iter()
    .map(|(effect, read)| row("minecraft:death_protection", &death_effect(effect), read))
    .collect();
    rows.extend([
        row("minecraft:consumable", r#"{"consume_seconds":-1}"#, Refused),
        row(
            "minecraft:kinetic_weapon",
            r#"{"contact_cooldown_ticks":-1}"#,
            Refused,
        ),
        row(
            "minecraft:instrument",
            &instrument("1.0", "1.0", "-1"),
            Refused,
        ),
        row(
            "minecraft:instrument",
            &instrument("1.0", "3.5e38", "1"),
            Refused,
        ),
        row(
            "minecraft:instrument",
            &instrument("-3.5e38", "1.0", "1"),
            Refused,
        ),
        row(
            "minecraft:instrument",
            &instrument("1.0", "1.0", "1"),
            Accepted,
        ),
        row(
            "minecraft:attribute_modifiers",
            r#"[{"type":"minecraft:armor","id":"mcrs:x","amount":1,"operation":"add_value","extra":1}]"#,
            Accepted,
        ),
        row("minecraft:tool", r#"{"rules":[],"speed":1}"#, Accepted),
        row("minecraft:equippable", r#"{"slot":"head","sound":"x"}"#, Accepted),
        row(
            "minecraft:potion_contents",
            r#"{"potion":"minecraft:water","color":1}"#,
            Accepted,
        ),
        row(
            "minecraft:bees",
            r#"[{"entity_data":{"id":"minecraft:pig"},"ticks_in_hive":1,"min_ticks_in_hive":1,"x":1}]"#,
            Accepted,
        ),
        row(
            "minecraft:enchantments",
            r#"{"minecraft:sharpness":1,"sharpness":2}"#,
            Refused,
        ),
    ]);
    rows
}

fn rows() -> Vec<Row> {
    use Read::{Accepted, Refused};
    let stone = |slot: usize| format!(r#"{{"slot":{slot},"item":"minecraft:stone"}}"#);
    let mut rows = vec![
        row("minecraft:custom_data", "{}", Accepted),
        row("minecraft:custom_data", r#""{a:1}""#, Accepted),
        row("minecraft:custom_data", r#""[1,2]""#, Refused),
        row("minecraft:custom_data", r#""{a:""#, Refused),
        row("minecraft:custom_data", "[1,2]", Refused),
        row("minecraft:custom_data", "3", Refused),
        row("minecraft:max_stack_size", "0", Refused),
        row("minecraft:max_stack_size", "1", Accepted),
        row("minecraft:max_stack_size", "99", Accepted),
        row("minecraft:max_stack_size", "100", Refused),
        row("minecraft:max_stack_size", "64", Accepted),
        row("minecraft:repair_cost", "-1", Refused),
        row("minecraft:repair_cost", "0", Accepted),
        row("minecraft:repair_cost", "2147483647", Accepted),
        row("minecraft:use_cooldown", r#"{"seconds":0.0}"#, Refused),
        row("minecraft:use_cooldown", r#"{"seconds":0.5}"#, Accepted),
        row("minecraft:can_place_on", "[]", Refused),
        row(
            "minecraft:can_place_on",
            r#"[{"blocks":"minecraft:stone"}]"#,
            Accepted,
        ),
        row("minecraft:profile", r#""a b""#, Refused),
        row("minecraft:profile", r#""aaaaaaaaaaaaaaaaa""#, Refused),
        row("minecraft:profile", r#""aaaaaaaaaaaaaaaa""#, Accepted),
        row("minecraft:jukebox_playable", r#""minecraft:cat""#, Accepted),
        row("minecraft:lore", r#"["a"]"#, Accepted),
        row(
            "minecraft:lore",
            &format!("[{}]", vec![r#""a""#; 256].join(",")),
            Accepted,
        ),
        row(
            "minecraft:lore",
            &format!("[{}]", vec![r#""a""#; 257].join(",")),
            Refused,
        ),
        row("minecraft:container", &format!("[{}]", stone(0)), Accepted),
        row(
            "minecraft:profile",
            r#"{"properties":[{"name":"a","value":"1"}]}"#,
            Accepted,
        ),
        row(
            "minecraft:written_book_content",
            &format!(r#"{{"title":"{}","author":"A"}}"#, "a".repeat(32)),
            Accepted,
        ),
        number_for_boolean("minecraft:enchantment_glint_override", "1"),
        row(
            "minecraft:container",
            &format!("[{},{}]", stone(0), stone(0)),
            Accepted,
        ),
        row(
            "minecraft:tooltip_display",
            r#"{"hidden_components":["minecraft:lore","minecraft:lore"]}"#,
            Accepted,
        ),
        row(
            "minecraft:container",
            r#"[{"slot":0,"item":{"id":"minecraft:stone","components":{"minecraft:creative_slot_lock":{}}}}]"#,
            Refused,
        ),
        row(
            "minecraft:container",
            r#"[{"slot":0,"item":{"id":"minecraft:stone","components":{"!minecraft:creative_slot_lock":{}}}}]"#,
            Refused,
        ),
        row(
            "minecraft:container",
            &format!("[{}]", vec![stone(0); 257].join(",")),
            Refused,
        ),
        row(
            "minecraft:lodestone_tracker",
            r#"{"target":{"dimension":"minecraft:overworld","pos":[1,64,-1]}}"#,
            Accepted,
        ),
        row(
            "minecraft:lodestone_tracker",
            r#"{"target":{"dimension":"minecraft:overworld","pos":[2147483647,-2147483648,40000000]}}"#,
            Accepted,
        ),
    ];
    rows.extend(number_rows());
    rows.extend(shaped_rows());
    rows.extend(holder_rows());
    rows.extend(record_rows());
    rows.extend(
        refused_fixture()
            .into_iter()
            .map(|refused| row(&refused.kind, &refused.input, Refused)),
    );
    rows
}

#[test]
fn the_saved_seed_accepts_and_refuses_each_row_in_json_and_nbt() {
    let mut failures = Vec::new();
    for row in rows() {
        let tag: NbtTag = free_nbt(&mut serde_json::Deserializer::from_str(&row.saved))
            .expect("the row holds JSON");
        let json = seed(
            &row.kind,
            &mut serde_json::Deserializer::from_str(&row.saved),
        );
        let nbt = seed(&row.kind, TagDeserializer(tag));
        if [json, nbt] != [row.json, row.nbt] {
            failures.push(format!(
                "{} {}: expected json {:?} and nbt {:?}, json {json:?}, nbt {nbt:?}",
                row.kind,
                row.saved.get(..120).unwrap_or(&row.saved),
                row.json,
                row.nbt
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
