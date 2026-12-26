#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "an application has no caller to return an error to"
)]

mod error;
mod fixture;
mod free_port;
mod unhex;
mod workspace;

pub use error::FixtureError;
pub use fixture::{Entry, Files, Fixture, FixtureFile, MANIFEST, Output, entry, fixture, table};
pub use free_port::free_port;
pub use unhex::unhex;
pub use workspace::workspace_root;
