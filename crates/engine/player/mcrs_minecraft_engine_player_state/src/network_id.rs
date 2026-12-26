use mcrs_minecraft_engine_session::PlayerSession;

pub fn player_network_id(session: PlayerSession) -> i32 {
    ((session.0 << 1) | 1).cast_signed()
}
