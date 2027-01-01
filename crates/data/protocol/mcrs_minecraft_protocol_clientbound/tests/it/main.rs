#![cfg(test)]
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
}
mod session {
    mod chat_wire;
    mod debug_views;
    mod display_packets;
    mod experience_packets;
    mod inventory_packets;
    mod join_packets;
    mod player_list;
    mod serverbound_game_packets;
    mod sound_entity;
    mod text;
    mod value_forms;
}
mod world {
    mod block_entity_wire;
    mod block_event_wire;
    mod chunk_wire;
    mod light_mask_order;
    mod light_update_fixtures;
}
mod common;

mod item;
