use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack_fixtures::{report_names, unhex};
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_resource::ResourceLocation;
use serde::Deserialize;
use serde::de::DeserializeOwned;

pub(crate) const VALUE_LEVEL: u32 = 3;

#[derive(Deserialize)]
struct SampleFile {
    samples: BTreeMap<String, Vec<Sample>>,
    predicates: BTreeMap<String, Vec<TypedSample>>,
}

#[derive(Deserialize)]
struct Sample {
    json: Option<String>,
    wire: String,
}

#[derive(Deserialize)]
struct TypedSample {
    #[serde(rename = "type")]
    kind: String,
    wire: String,
}

#[derive(Deserialize)]
struct WireReads {
    decodes: Vec<TypedSample>,
}

pub(crate) fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = Path::new(env!("MCRS_WORKSPACE_ROOT"))
        .join("docs/spec/fixtures")
        .join(name);
    serde_json::from_str(&fs::read_to_string(path).expect("the fixture exists"))
        .expect("the fixture has its schema")
}

pub(crate) fn component(name: &str) -> ComponentType {
    let kind = DataComponentType::ALL
        .iter()
        .find(|kind| kind.location().to_string().as_str() == name)
        .unwrap_or_else(|| panic!("{name} is a component type"));
    ComponentType(kind.id().number())
}

#[test]
fn the_check_bounds_each_recorded_value_and_refuses_each_recorded_decode_error() {
    let samples: SampleFile = fixture("item-component-samples.json");
    let valid = samples
        .samples
        .iter()
        .flat_map(|(kind, samples)| samples.iter().map(|sample| (kind.as_str(), &sample.wire)))
        .chain(
            samples
                .predicates
                .values()
                .flatten()
                .map(|sample| (sample.kind.as_str(), &sample.wire)),
        );
    for (kind, wire) in valid {
        let bytes = [unhex(wire).expect("the sample is hex"), vec![0xff]].concat();
        let mut input = bytes.as_slice();
        let value = SHAPES.check(component(kind), &mut input, VALUE_LEVEL);
        assert_eq!(value.map(<[u8]>::len), Ok(bytes.len() - 1), "{kind} {wire}");
        assert_eq!(input, [0xff], "{kind} {wire}");
    }

    let reads: WireReads = fixture("item-component-wire-reads.json");
    for read in &reads.decodes {
        let bytes = unhex(&read.wire).expect("the case is hex");
        let checked = SHAPES.check(component(&read.kind), &mut bytes.as_slice(), VALUE_LEVEL);
        assert!(checked.is_err(), "{} {}", read.kind, read.wire);
    }
}

#[test]
fn the_check_counts_no_level_of_a_field_that_the_saved_writer_omits_as_its_default() {
    let kind = component("minecraft:custom_model_data");
    let cases: [(&[u8], Result<usize, ShapeError>); 2] = [
        (&[0, 0, 0, 0], Ok(4)),
        (&[1, 0x3f, 0x80, 0, 0, 0, 0, 0], Err(ShapeError::TooDeep)),
    ];
    for (wire, expected) in cases {
        let checked = SHAPES.check(kind, &mut &wire[..], MAX_DEPTH);
        assert_eq!(checked.map(<[u8]>::len), expected, "{wire:02x?}");
    }
}

fn var_int(bytes: &[u8]) -> Option<u32> {
    let mut value = 0;
    for (index, byte) in bytes.iter().enumerate().take(5) {
        value |= u32::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return (index + 1 == bytes.len()).then_some(value);
        }
    }
    None
}

#[test]
fn the_report_names_give_the_recorded_id_of_each_entry_sample() {
    let samples: SampleFile = fixture("item-component-samples.json");
    let mut witnessed = 0;
    for (kind, samples) in &samples.samples {
        let root = SHAPES
            .component_root(component(kind))
            .expect("each component type has a root");
        let Some(&Shape::Entry(table)) = SHAPES.node(root) else {
            continue;
        };
        for sample in samples {
            let Some(json) = &sample.json else {
                continue;
            };
            let name: String = serde_json::from_str(json).expect("the sample is a name");
            let name = ResourceLocation::read(&name).expect("the sample is a resource location");
            let wire = var_int(&unhex(&sample.wire).expect("the sample is hex"));
            assert_eq!(
                report_names().unwrap().id(table, name).map(u32::from),
                wire,
                "{kind} {name}"
            );
            witnessed += 1;
        }
    }
    assert!(witnessed > 0);
}
