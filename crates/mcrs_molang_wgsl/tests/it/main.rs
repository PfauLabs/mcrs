#![cfg(test)]
#![expect(
    clippy::disallowed_methods,
    reason = "the corpus and the program count come from the environment"
)]

mod corpus;
mod device;
mod gpu_fuzz;
mod lowering;
mod twin;
