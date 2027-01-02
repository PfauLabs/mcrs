#![cfg(test)]
#![recursion_limit = "256"]
#![expect(
    clippy::disallowed_methods,
    reason = "the test finds the vanilla server to join through the environment"
)]

mod bungeecord_forwarding;
mod dimension_routers;
mod shutdown;
mod support;
mod vanilla_server;
