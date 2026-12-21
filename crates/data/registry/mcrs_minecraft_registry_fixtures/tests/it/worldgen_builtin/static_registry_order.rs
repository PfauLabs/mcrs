use std::collections::BTreeMap;

use mcrs_minecraft_registry_fixtures::test_registries;
use serde::Deserialize;

#[derive(Deserialize)]
struct RegistryReport {
    entries: BTreeMap<String, EntryReport>,
}

#[derive(Deserialize)]
struct EntryReport {
    protocol_id: u16,
}

#[test]
fn reported_static_registries_are_declared_in_protocol_id_order() {
    let path = std::fs::canonicalize("../../../..")
        .unwrap()
        .join("assets/mcrs/reports/registries.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let report: BTreeMap<String, RegistryReport> = serde_json::from_str(&text).unwrap();
    for (name, registry) in report {
        let mut reported: Vec<(u16, String)> = (registry.entries.into_iter())
            .map(|(entry, report)| (report.protocol_id, entry))
            .collect();
        reported.sort();
        let declared = test_registries()
            .names_of(&mcrs_minecraft_resource::ResourceLocationBuf::read(&name).unwrap())
            .unwrap_or_else(|| panic!("{name} is not declared"));
        let declared: Vec<String> = declared.iter().map(ToString::to_string).collect();
        let reported: Vec<String> = reported.into_iter().map(|(_, entry)| entry).collect();
        assert_eq!(declared, reported, "{name}");
    }
}
