#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "an application has no caller to return an error to"
)]

mod error;
mod fixture;
mod unhex;

pub use fixture::{Fixture, FixtureFile, fixture};
pub use unhex::unhex;
