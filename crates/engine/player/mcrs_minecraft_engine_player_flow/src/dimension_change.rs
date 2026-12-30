use mcrs_minecraft_engine_player_state::TeleportRefusal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DimensionChangeError {
    #[error("no other running dimension is the one the player changes to")]
    NoDimension,
    #[error("the old world holds no such player")]
    NoPlayer,
    #[error("the player lacks the state its arrival sends")]
    NoArrivalState,
    #[error("the world does not take hits")]
    NoHitQueue,
    #[error("the world does not take swings")]
    NoSwings,
    #[error("{0}")]
    Teleport(TeleportRefusal),
}
