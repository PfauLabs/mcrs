use std::env;

#[expect(
    clippy::disallowed_methods,
    reason = "the corpus and the case counts of the tests come from the environment"
)]
fn variable(name: &str) -> Option<String> {
    env::var(name).ok()
}

#[must_use]
pub fn corpus_path() -> Option<String> {
    variable("MCRS_MOLANG_CORPUS")
}

#[must_use]
pub fn proptest_cases(default: u32) -> u32 {
    variable("PROPTEST_CASES")
        .and_then(|text| text.parse().ok())
        .unwrap_or(default)
}

#[must_use]
pub fn gpu_fuzz_programs(default: usize) -> usize {
    variable("MCRS_GPU_FUZZ_PROGRAMS")
        .and_then(|text| text.parse().ok())
        .unwrap_or(default)
}
