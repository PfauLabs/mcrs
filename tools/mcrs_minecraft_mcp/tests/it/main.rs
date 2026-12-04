#![cfg(test)]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "the tests speak MCP, whose messages are open JSON objects"
)]

mod lifecycle;
mod orphans;
mod sessions;
mod support;
