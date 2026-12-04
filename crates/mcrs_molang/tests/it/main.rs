#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    reason = "the corpus and the proptest case count come from the environment"
)]

mod channel_class;
mod corpus;
mod differential;
#[path = "../entity_queries/mod.rs"]
mod entity_queries;
#[path = "../generator/mod.rs"]
mod generator;
mod spec;
mod wgsl;
