use std::fs;

use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::SavedSeed;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::read_saved_bytes;
use mcrs_minecraft_item_stack::read_saved_component;
use mcrs_minecraft_item_stack_fixtures::ReportNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_fixtures::same;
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

#[derive(Clone, Copy)]
enum Expected {
    Is(Read),
    AsTyped,
}

struct Row {
    kind: String,
    saved: String,
    expected: Expected,
}

fn row(kind: &str, saved: &str, expected: Expected) -> Row {
    Row {
        kind: kind.to_owned(),
        saved: saved.to_owned(),
        expected,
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
    let path = std::path::Path::new(env!("MCRS_WORKSPACE_ROOT"))
        .join("docs/spec/fixtures/item-component-samples.json");
    let text = fs::read_to_string(path).expect("the samples fixture exists");
    let file: SampleFile = serde_json::from_str(&text).expect("the fixture has its schema");
    file.refused
}

enum Parity {
    NotTyped,
    Same,
    Differs(String),
}

fn parity(source: &str, name: &str, tag: &NbtTag) -> Parity {
    let typed = read_saved_component(location(name), tag, names());
    let component = component(name);
    let mut bytes = Vec::new();
    let seed =
        read_saved_bytes(component, tag, names(), &mut bytes).map(|read| read.map(<[u8]>::to_vec));
    match (typed, seed) {
        (Ok(None), _) => Parity::NotTyped,
        (Err(_), Err(_)) => Parity::Same,
        (Ok(Some(builtin)), Ok(Some(bytes))) => {
            let mut typed = shaped::stone();
            typed.put_entry(PatchEntry::Value(builtin));
            let typed = shaped::saved_value(&typed, name);
            let seed = shaped::saved_value(&shaped::shaped_stack(component, bytes), name);
            if same(&typed, &seed) {
                Parity::Same
            } else {
                Parity::Differs(format!("{source} {name}: typed {typed:?}, seed {seed:?}"))
            }
        }
        (typed, seed) => {
            Parity::Differs(format!("{source} {name}: typed {typed:?}, seed {seed:?}"))
        }
    }
}

fn differences(sources: Vec<(String, String, NbtTag)>) -> Vec<String> {
    let mut compared = 0;
    let mut differences = Vec::new();
    for (source, name, tag) in sources {
        match parity(&source, &name, &tag) {
            Parity::NotTyped => continue,
            Parity::Same => {}
            Parity::Differs(difference) => differences.push(difference),
        }
        compared += 1;
    }
    assert!(compared > 0, "the sources hold typed values");
    differences
}

#[test]
fn the_seed_reads_each_recorded_typed_value_as_the_typed_read_does() {
    let mut sources = shaped::golden_sources();
    sources.extend(shaped::plain_sources());
    let differences = differences(sources);
    assert!(differences.is_empty(), "{differences:#?}");
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_seed_reads_each_item_definition_as_the_typed_read_does() {
        let differences = differences(shaped::definition_sources());
        assert!(differences.is_empty(), "{differences:#?}");
    }
}

fn shaped_rows() -> Vec<Row> {
    use Expected::Is;
    use Read::{Accepted, Refused};
    vec![
        row(
            "minecraft:block_state",
            r#"{"a":"1","b":"2"}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:block_state",
            r#"{"b":"2","a":"1"}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:block_state",
            r#"{"a":"1","a":"2"}"#,
            Is(Accepted),
        ),
        row("minecraft:block_state", r#"{"level":1}"#, Is(Refused)),
        row("minecraft:block_state", r#"{"level":true}"#, Is(Refused)),
        row("minecraft:block_state", r#"["a"]"#, Is(Refused)),
        row("minecraft:custom_model_data", "{}", Is(Accepted)),
        row(
            "minecraft:custom_model_data",
            r#"{"floats":[1.5],"flags":[true],"strings":["a"],"colors":[16711680,[1.0,0.0,0.5]]}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:custom_model_data",
            r#"{"colors":[[1.0,0.0]]}"#,
            Is(Refused),
        ),
        row(
            "minecraft:custom_model_data",
            r#"{"floats":["a"]}"#,
            Is(Refused),
        ),
        row(
            "minecraft:custom_model_data",
            r#"{"flags":[2]}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:firework_explosion",
            r#"{"shape":"star","colors":[1,2],"fade_colors":[3],"has_trail":true,"has_twinkle":false}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:firework_explosion",
            r#"{"shape":"small_ball"}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:firework_explosion",
            r#"{"shape":"no_such_shape"}"#,
            Is(Refused),
        ),
        row("minecraft:firework_explosion", "{}", Is(Refused)),
    ]
}

fn rows() -> Vec<Row> {
    use Expected::{AsTyped, Is};
    use Read::{Accepted, Refused};
    let stone = |slot: usize| format!(r#"{{"slot":{slot},"item":"minecraft:stone"}}"#);
    let mut rows = vec![
        row("minecraft:custom_data", "{}", Is(Accepted)),
        row("minecraft:custom_data", r#""{a:1}""#, Is(Accepted)),
        row("minecraft:custom_data", r#""[1,2]""#, Is(Refused)),
        row("minecraft:custom_data", r#""{a:""#, Is(Refused)),
        row("minecraft:custom_data", "[1,2]", Is(Refused)),
        row("minecraft:custom_data", "3", Is(Refused)),
        row("minecraft:max_stack_size", "0", Is(Refused)),
        row("minecraft:max_stack_size", "1", Is(Accepted)),
        row("minecraft:max_stack_size", "99", Is(Accepted)),
        row("minecraft:max_stack_size", "100", Is(Refused)),
        row("minecraft:max_stack_size", "64", Is(Accepted)),
        row("minecraft:use_cooldown", r#"{"seconds":0.0}"#, Is(Refused)),
        row("minecraft:use_cooldown", r#"{"seconds":0.5}"#, Is(Accepted)),
        row("minecraft:can_place_on", "[]", Is(Refused)),
        row(
            "minecraft:can_place_on",
            r#"[{"blocks":"minecraft:stone"}]"#,
            Is(Accepted),
        ),
        row("minecraft:profile", r#""a b""#, Is(Refused)),
        row("minecraft:profile", r#""aaaaaaaaaaaaaaaaa""#, Is(Refused)),
        row("minecraft:profile", r#""aaaaaaaaaaaaaaaa""#, Is(Accepted)),
        row(
            "minecraft:jukebox_playable",
            r#""minecraft:cat""#,
            Is(Accepted),
        ),
        row("minecraft:lore", r#"["a"]"#, Is(Accepted)),
        row(
            "minecraft:lore",
            &format!("[{}]", vec![r#""a""#; 256].join(",")),
            Is(Accepted),
        ),
        row(
            "minecraft:lore",
            &format!("[{}]", vec![r#""a""#; 257].join(",")),
            Is(Refused),
        ),
        row(
            "minecraft:container",
            &format!("[{}]", stone(0)),
            Is(Accepted),
        ),
        row(
            "minecraft:profile",
            r#"{"properties":[{"name":"a","value":"1"}]}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:written_book_content",
            &format!(r#"{{"title":"{}","author":"A"}}"#, "a".repeat(32)),
            Is(Accepted),
        ),
        row("minecraft:enchantment_glint_override", "1", AsTyped),
        row(
            "minecraft:container",
            &format!("[{},{}]", stone(0), stone(0)),
            Is(Accepted),
        ),
        row(
            "minecraft:tooltip_display",
            r#"{"hidden_components":["minecraft:lore","minecraft:lore"]}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:container",
            r#"[{"slot":0,"item":{"id":"minecraft:stone","components":{"minecraft:creative_slot_lock":{}}}}]"#,
            Is(Accepted),
        ),
        row(
            "minecraft:container",
            &format!("[{}]", vec![stone(0); 257].join(",")),
            Is(Refused),
        ),
        row(
            "minecraft:lodestone_tracker",
            r#"{"target":{"dimension":"minecraft:overworld","pos":[1,64,-1]}}"#,
            Is(Accepted),
        ),
        row(
            "minecraft:lodestone_tracker",
            r#"{"target":{"dimension":"minecraft:overworld","pos":[2147483647,-2147483648,40000000]}}"#,
            Is(Accepted),
        ),
    ];
    rows.extend(shaped_rows());
    rows.extend(refused_fixture().into_iter().map(|refused| Row {
        kind: refused.kind,
        saved: refused.input,
        expected: Is(Refused),
    }));
    rows
}

#[test]
fn the_saved_seed_accepts_and_refuses_what_the_typed_read_does() {
    let mut failures = Vec::new();
    for row in rows() {
        let tag: NbtTag = serde_json::from_str(&row.saved).expect("the row holds JSON");
        let typed = read_saved_component(location(&row.kind), &tag, names());
        let typed = match typed {
            Ok(Some(_)) => Some(Read::Accepted),
            Ok(None) => None,
            Err(_) => Some(Read::Refused),
        };
        let expected = match row.expected {
            Expected::Is(read) => read,
            Expected::AsTyped => typed.unwrap_or_else(|| panic!("{} is a typed type", row.kind)),
        };
        let json = seed(
            &row.kind,
            &mut serde_json::Deserializer::from_str(&row.saved),
        );
        let nbt = seed(&row.kind, TagDeserializer(tag));
        if typed.unwrap_or(expected) != expected || [json, nbt] != [expected; 2] {
            failures.push(format!(
                "{} {}: expected {expected:?}, typed {typed:?}, json {json:?}, nbt {nbt:?}",
                row.kind,
                row.saved.get(..120).unwrap_or(&row.saved)
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
