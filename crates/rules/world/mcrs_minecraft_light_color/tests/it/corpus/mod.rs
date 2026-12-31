use mcrs_minecraft_block::definition::Blocks;

pub fn blocks() -> &'static Blocks {
    &mcrs_minecraft_registry_fixtures::test_corpus().0
}
