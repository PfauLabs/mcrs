#![cfg(test)]
#![expect(clippy::unreachable, reason = "a test reports a failure by panicking")]
#![expect(clippy::disallowed_types, reason = "test input is written as JSON")]

mod codec {
    mod alloc_free;
    mod decoder_advances_reader;
    mod packet_tables;
    mod registry_ids;
}
mod entity {
    mod entity_movement_codecs;
    mod entity_packets;
    mod lp_vec3;
}
mod session {
    mod chat_wire;
    mod inventory_packets;
    mod join_packets;
    mod serverbound_game_packets;
    mod text;
}
mod world {
    mod block_entity_wire;
    mod block_event_wire;
    mod chunk_wire;
    mod column_pos_wire;
    mod light_update_fixtures;
}
mod common;

mod item;
