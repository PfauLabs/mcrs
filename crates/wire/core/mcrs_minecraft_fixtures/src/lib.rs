#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "an application has no caller to return an error to"
)]

mod error;
mod fixture;
mod unhex;

pub use error::FixtureError;
pub use fixture::{
    Entry, Files, Fixture, FixtureFile, MANIFEST, Output, entry, fixture, table, try_fixture,
};
pub use unhex::unhex;
