use mcrs_minecraft_registry_fixtures::sorted;
use std::fs;

use mcrs_minecraft_dev_machine::workspace_root;
use mcrs_minecraft_registries::ClientPacks;
use mcrs_minecraft_registry_fixtures::{sent_by, test_registries};
use mcrs_minecraft_snbt::parse_tag;

#[test]
fn each_recorded_enchantment_is_sent_as_the_game_sends_it() {
    let path = workspace_root()
        .expect("the test runs inside the workspace")
        .join("docs/spec/fixtures/enchantment-network/registry_values.txt");
    let recorded = fs::read_to_string(path).expect("the fixture is readable");
    let sent = sent_by(test_registries(), ClientPacks::Unknown);
    let mut checked = 0;
    for line in recorded.lines() {
        let mut parts = line.splitn(3, ' ');
        let (Some(registry), Some(entry), Some(value)) = (parts.next(), parts.next(), parts.next())
        else {
            panic!("not a registry, an entry and a value: {line}");
        };
        let ours = sent
            .registries
            .iter()
            .filter(|(key, _)| key.as_str() == registry)
            .flat_map(|(_, entries)| entries)
            .find(|(name, _)| name.as_str() == entry)
            .and_then(|(_, data)| data.clone())
            .map(sorted);
        let theirs = sorted(parse_tag(value).expect("the recorded value is text NBT"));
        assert_eq!(ours, Some(theirs), "{entry}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}
