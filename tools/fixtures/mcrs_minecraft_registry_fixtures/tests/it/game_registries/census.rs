use bytes::Buf;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_worldgen_fixtures::dump_string;
use std::collections::HashMap;

const MAGIC: &[u8; 8] = b"MCREGCE0";

struct DumpAttribute {
    id: String,
    default: f64,
    min: f64,
    max: f64,
    syncable: bool,
}

struct Census {
    ids: HashMap<String, Vec<String>>,
    attributes: Vec<DumpAttribute>,
}

fn read_census() -> Census {
    let mut r = bytes::Bytes::from(fixture("registry_census").dump(MAGIC));
    let ids = (0..r.get_u32_le())
        .map(|_| {
            let registry = dump_string(&mut r);
            let entries = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
            (registry, entries)
        })
        .collect();
    let attributes = (0..r.get_u32_le())
        .map(|_| DumpAttribute {
            id: dump_string(&mut r),
            default: r.get_f64_le(),
            min: r.get_f64_le(),
            max: r.get_f64_le(),
            syncable: r.get_u8() == 1,
        })
        .collect();
    assert!(r.is_empty(), "{} trailing bytes", r.len());
    Census { ids, attributes }
}

#[test]
fn attributes_match_the_registry_entry_for_entry() {
    let census = read_census();
    assert_eq!(Attribute::ALL.len(), census.attributes.len());
    let order: Vec<String> = census.attributes.iter().map(|a| a.id.clone()).collect();
    assert_eq!(order, census.ids["minecraft:attribute"]);
    for (attribute, theirs) in Attribute::ALL.iter().zip(&census.attributes) {
        let ours = attribute.definition();
        assert_eq!(attribute.location().to_string(), theirs.id);
        assert_eq!(
            ours.default.to_bits(),
            theirs.default.to_bits(),
            "{} default",
            theirs.id
        );
        assert_eq!(
            ours.range.min.to_bits(),
            theirs.min.to_bits(),
            "{} min",
            theirs.id
        );
        assert_eq!(
            ours.range.max.to_bits(),
            theirs.max.to_bits(),
            "{} max",
            theirs.id
        );
        assert_eq!(ours.syncable, theirs.syncable, "{} syncable", theirs.id);
    }
}
