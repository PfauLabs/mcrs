use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use mcrs_minecraft_item::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item::kind::decode_component_value;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_wire::Encode;
use serde::Deserialize;

#[derive(Deserialize)]
struct SampleFile {
    samples: BTreeMap<String, Vec<Sample>>,
}

#[derive(Deserialize)]
struct Sample {
    wire: String,
}

fn sorted(tag: NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(mut compound) => {
            compound.child_tags = compound
                .child_tags
                .into_iter()
                .map(|(key, value)| (key, sorted(value)))
                .collect();
            compound.child_tags.sort_by(|a, b| a.0.cmp(&b.0));
            NbtTag::Compound(compound)
        }
        NbtTag::List(list) => NbtTag::List(list.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn network_nbt(mut bytes: &[u8]) -> NbtTag {
    let tag = mcrs_minecraft_nbt_serde::decode_wire(&mut bytes).unwrap();
    assert!(bytes.is_empty(), "the wire form is one network NBT");
    sorted(tag)
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

#[test]
fn a_type_whose_wire_form_is_its_saved_nbt_has_the_nbt_wire_flag_and_writes_the_recorded_tree() {
    let path = Path::new(env!("MCRS_WORKSPACE_ROOT"))
        .join("docs/spec/fixtures/item-component-samples.json");
    let file: SampleFile = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    for kind in [
        DataComponentType::BucketEntityData,
        DataComponentType::ContainerLoot,
    ] {
        assert!(kind.is_nbt_wire(), "{kind:?}");
        for sample in &file.samples[kind.as_static_str()] {
            let wire = hex(&sample.wire);
            let mut rest = &wire[..];
            let value = decode_component_value(kind, &mut rest).unwrap();
            assert!(rest.is_empty(), "{kind:?}");
            let mut written = Vec::new();
            value.encode(&mut written).unwrap();
            assert_eq!(network_nbt(&written), network_nbt(&wire), "{kind:?}");
        }
    }
}
