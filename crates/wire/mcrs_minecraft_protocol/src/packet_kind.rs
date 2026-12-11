#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    EntityMove,
    PlayerInfo,
    Replication,
    Chunk,
    Other,
}

impl PacketKind {
    pub const ALL: [Self; 5] = [
        Self::EntityMove,
        Self::PlayerInfo,
        Self::Replication,
        Self::Chunk,
        Self::Other,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::EntityMove => "move",
            Self::PlayerInfo => "player info",
            Self::Replication => "muxer",
            Self::Chunk => "chunk",
            Self::Other => "other",
        }
    }
}
