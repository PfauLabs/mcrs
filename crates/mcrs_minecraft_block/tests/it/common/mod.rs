use mcrs_minecraft_block::definition::BlockDefinitions;

pub fn corpus() -> &'static BlockDefinitions {
    &mcrs_minecraft_game_registries::test_corpus::test_corpus().0
}

pub fn assert_no_mismatches(what: &str, mismatches: Vec<String>) {
    assert!(
        mismatches.is_empty(),
        "{} {what}:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
