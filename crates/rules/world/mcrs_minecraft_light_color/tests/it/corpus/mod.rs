use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_item::Items;

pub fn blocks() -> &'static Blocks {
    &mcrs_minecraft_registry_fixtures::test_corpus().0
}

pub fn items() -> &'static Items {
    &mcrs_minecraft_registry_fixtures::test_corpus().1
}
