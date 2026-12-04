#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    reason = "a round trip compares the JSON value"
)]

mod common;

mod asset;
mod colors;
mod corpus;
mod item_light;
mod oracle;
