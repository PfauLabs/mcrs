use mcrs_minecraft_registry_fixtures::sorted_json;
use std::fs;

use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_registries::{Named, Resolve};
use mcrs_minecraft_registry_fixtures::{read_named, test_registries};

#[test]
fn each_vanilla_enchantment_writes_its_source_and_reads_back_from_nbt() {
    let directory = mcrs_minecraft_client_jar::vanilla_dir()
        .expect("the vanilla data pack is installed")
        .join("enchantment");
    let registries = test_registries();
    let mut checked = 0;
    for entry in fs::read_dir(directory).expect("the pack has enchantments") {
        let path = entry.expect("the directory lists its entries").path();
        let text = fs::read_to_string(&path).expect("the file is readable");
        let file: EnchantmentFile = read_named(registries, &text)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let named = file.name(registries).expect("the registries name the file");

        let written = serde_json::to_string(&named).expect("the file writes as JSON");
        assert_eq!(
            sorted_json(&written).expect("JSON"),
            sorted_json(&text).expect("JSON"),
            "{}",
            path.display()
        );

        let tag = to_nbt_tag(&named).expect("the file writes as NBT");
        let back: EnchantmentFile<Named> = from_tag(tag).expect("the written file reads");
        let back = EnchantmentFile::resolve(back, registries).expect("the written file resolves");
        assert_eq!(back, file, "{}", path.display());
        checked += 1;
    }
    assert!(checked > 0);
}
