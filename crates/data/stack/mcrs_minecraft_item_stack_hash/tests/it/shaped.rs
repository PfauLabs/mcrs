use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_wire::Decode;
use std::collections::BTreeMap;
use std::fs;
use std::str::FromStr;

use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec as shape_codec;
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
use mcrs_minecraft_item_stack_fixtures::ReportNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::hash_stack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_stack_wire::HashedComponent;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use serde::Deserialize;

use crate::common::golden_cases;
use mcrs_minecraft_fixtures::unhex;

pub(crate) const VALUE_LEVEL: u32 = 3;
const STONE: &str = "minecraft:stone";
const NO_SAVED_FORM: [&str; 3] = [
    "minecraft:additional_trade_cost",
    "minecraft:creative_slot_lock",
    "minecraft:map_post_processing",
];

#[derive(Deserialize)]
pub(crate) struct SampleFile {
    pub(crate) samples: BTreeMap<String, Vec<Sample>>,
}

#[derive(Deserialize)]
pub(crate) struct Sample {
    json: Option<String>,
    nbt: Option<String>,
    saved_source: Option<String>,
    hash: Option<i32>,
    pub(crate) wire: String,
}

pub(crate) fn workspace(path: &str) -> std::path::PathBuf {
    std::fs::canonicalize("../../../..").unwrap().join(path)
}

pub(crate) fn names() -> &'static ReportNames {
    report_names().expect("the report names load")
}

pub(crate) fn component(name: &str) -> ComponentType {
    let location = ResourceLocation::read(name).expect("the type name is valid");
    let kind = DataComponentType::ALL
        .iter()
        .find(|kind| kind.location() == location)
        .unwrap_or_else(|| panic!("{name} is a component type"));
    ComponentType(kind.id().number())
}

pub(crate) fn network_nbt(hex: &str) -> NbtTag {
    NbtTag::decode(&mut &*unhex(hex)).expect("the sample holds network NBT")
}

pub(crate) fn stone() -> ItemTemplate {
    let kind = names()
        .id(
            NameTable::Item,
            ResourceLocation::read(STONE).expect("the name is valid"),
        )
        .expect("stone is an item");
    crate::common::stack(kind, 1)
}

pub(crate) fn shaped_stack(component: ComponentType, value: Vec<u8>) -> ItemTemplate {
    let mut stack = stone();
    stack.put_entry(PatchEntry::Value(UndecodedWireValue::new(component, value)));
    stack
}

pub(crate) fn saved_value(stack: &ItemTemplate, name: &str) -> NbtTag {
    let saved = write_saved(stack, names()).expect("the stack has a saved form");
    let Some(TagRef::Compound(components)) = saved.get("components") else {
        panic!("{name} has a saved component");
    };
    components
        .get(name)
        .unwrap_or_else(|| panic!("{name} is saved"))
        .to_tag()
}

fn hash(stack: &ItemTemplate, scratch: &mut HashScratch) -> Vec<HashedComponent> {
    hash_stack(Some(stack), names(), scratch)
        .expect("the stack has a hash")
        .expect("the stack is not empty")
        .values
}

#[test]
fn the_walk_writes_the_recorded_saved_form_and_hash_of_each_shaped_sample() {
    let file: SampleFile = serde_json::from_str(
        &fs::read_to_string(workspace("docs/spec/fixtures/item-component-samples.json"))
            .expect("the fixture exists"),
    )
    .expect("the fixture has its schema");
    let mut scratch = HashScratch::default();
    let mut shaped = 0;
    let mut refused = Vec::new();
    for (name, samples) in &file.samples {
        let component = component(name);
        for sample in samples {
            let wire = unhex(&sample.wire);
            let mut value = Vec::new();
            shape_codec::read_wire(
                &SHAPES,
                component,
                &mut wire.as_slice(),
                VALUE_LEVEL,
                names(),
                &mut value,
                &mut Budget::default(),
            )
            .unwrap_or_else(|error| panic!("{name} {}: {error:?}", sample.wire));
            let Some(saved) = Saved::new(SHAPES, component, &value, names()) else {
                refused.push(name.as_str());
                continue;
            };
            let json = serde_json::to_string(&saved).expect("the walk writes JSON");
            let json: NbtTag = serde_json::from_str(&json).expect("the walk JSON parses");
            let expected: NbtTag =
                serde_json::from_str(sample.json.as_deref().expect("a saved sample has JSON"))
                    .expect("the sample JSON parses");
            assert!(
                json.eq_unordered(&expected),
                "{name} {}: {json:?}",
                sample.wire
            );
            let stack = shaped_stack(component, value);
            let nbt = saved_value(&stack, name);
            let recorded = network_nbt(sample.nbt.as_deref().expect("a saved sample has NBT"));
            assert!(
                nbt.eq_unordered(&recorded),
                "{name} {}: {nbt:?}",
                sample.wire
            );
            if let Some(expected) = sample.hash {
                assert_eq!(
                    hash(&stack, &mut scratch),
                    [HashedComponent {
                        component,
                        hash: expected,
                    }],
                    "{name} {}",
                    sample.wire
                );
            }
            shaped += 1;
        }
    }
    refused.sort_unstable();
    refused.dedup();
    assert_eq!(refused, NO_SAVED_FORM);
    assert!(shaped >= 74, "each of the 74 types has a sample: {shaped}");
}

fn saved_stack(name: &str, value: NbtTag) -> NbtCompound {
    let mut components = NbtCompound::new();
    components.insert(name, value);
    let mut stack = NbtCompound::new();
    stack.insert("id", NbtTag::String(STONE.into()));
    stack.insert("components", NbtTag::Compound(components));
    stack
}

#[test]
fn the_saved_read_of_each_shaped_sample_writes_its_saved_form_back() {
    let file: SampleFile = serde_json::from_str(
        &fs::read_to_string(workspace("docs/spec/fixtures/item-component-samples.json"))
            .expect("the fixture exists"),
    )
    .expect("the fixture has its schema");
    let mut read = 0;
    for (name, samples) in &file.samples {
        let component = component(name);
        for sample in samples {
            let (Some(json), Some(nbt)) = (sample.json.as_deref(), sample.nbt.as_deref()) else {
                continue;
            };
            let recorded = network_nbt(nbt);
            let json: Option<NbtTag> = sample.saved_source.is_none().then(|| {
                free_nbt(&mut serde_json::Deserializer::from_str(json))
                    .expect("the sample JSON parses")
            });
            for saved in [Some(recorded.clone()), json].into_iter().flatten() {
                let stack = read_saved(&saved_stack(name, saved), names())
                    .unwrap_or_else(|error| panic!("{name} {}: {error:?}", sample.wire));
                assert!(
                    matches!(
                        &stack.patch()[..],
                        [PatchEntry::Value(value)] if value.component() == component
                    ),
                    "{name}: {:?}",
                    stack.patch()
                );
                let written = saved_value(&stack, name);
                assert!(
                    written.eq_unordered(&recorded),
                    "{name} {}: {written:?}",
                    sample.wire
                );
                read += 1;
            }
        }
    }
    assert!(read >= 74, "each of the 74 types has a sample: {read}");
}

#[test]
fn a_saved_value_that_breaks_its_shape_is_an_error_of_its_type() {
    let name = "minecraft:damage_resistant";
    let saved = saved_stack(name, NbtTag::Int(5));
    assert_eq!(
        read_saved(&saved, names()),
        Err(SavedError::BadShapedValue(component(name)))
    );
}

pub(crate) fn golden_sources() -> Vec<(String, String, NbtTag)> {
    golden_cases(GoldenSet::All)
        .into_iter()
        .map(|golden| {
            (
                golden.case.to_owned(),
                format!("minecraft:{}", golden.kind),
                network_nbt(&golden.nbt),
            )
        })
        .collect()
}

pub(crate) fn plain_sources() -> Vec<(String, String, NbtTag)> {
    #[derive(Deserialize)]
    struct Plain {
        values: Vec<PlainValue>,
    }
    #[derive(Deserialize)]
    struct PlainValue {
        kind: String,
        nbt: Option<String>,
    }
    let plain: Plain =
        serde_json::from_str(&fixture("item_plain").text()).expect("the plain golden is JSON");
    plain
        .values
        .into_iter()
        .filter_map(|value| {
            let nbt = network_nbt(&value.nbt?);
            Some((
                "item_plain".to_owned(),
                format!("minecraft:{}", value.kind),
                nbt,
            ))
        })
        .collect()
}

const TEXTS: [&str; 2] = [
    r#"{"text":"a","hover_event":{"action":"show_entity","id":"minecraft:pig","uuid":[1,-2,3,-4]}}"#,
    r#"{"text":"a","color":"red","bold":true,"extra":["b",{"text":"c","italic":false}]}"#,
];

#[test]
fn the_walk_writes_the_json_of_a_text_that_the_typed_codec_writes() {
    let name = "minecraft:custom_name";
    let component = component(name);
    for json in TEXTS {
        let text: Text = Text::from_str(json).expect("the text parses");
        let tag = to_nbt_tag(&text).expect("the text has an NBT form");
        let mut bytes = Vec::new();
        read_saved_bytes(component, &tag, names(), &mut bytes)
            .expect("the saved text reads")
            .expect("the custom name has a saved seed");
        let saved =
            Saved::new(SHAPES, component, &bytes, names()).expect("a text has a saved form");
        let walked = serde_json::to_value(&saved).expect("the walk writes JSON");
        let expected = serde_json::to_value(&text).expect("the text writes JSON");
        assert_eq!(walked, expected, "{json}");
    }
}
