#![cfg(test)]

mod client_information;
mod frames_golden;
mod handshake_and_payloads;
#[expect(dead_code, reason = "shared module, only some helpers are read here")]
#[path = "../../../core/mcrs_minecraft_core/tests/it/identifier_rows.rs"]
mod identifier_rows;
mod identifier_wire;
mod packet_io;
mod registry_data;

fn encoded(value: &impl mcrs_minecraft_protocol::Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}
