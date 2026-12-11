use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};

#[test]
fn the_server_registries_name_every_table_and_tag_of_the_reports() {
    let items = test_item_table();
    let names = RegistryNames::new(test_registries(), &items);
    assert_eq!(
        report_names().unwrap().differences(&names),
        Vec::<String>::new()
    );
}
