use mcrs_minecraft_engine_packet_events::PlayTable;
use mcrs_minecraft_engine_packet_events::Triggers;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound;

pub const GAME_CLIENTBOUND: PlayTable = PlayTable::new(
    &game_clientbound::TABLE,
    game_clientbound::visit::<Triggers>,
);
