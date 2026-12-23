use mcrs_metrics::Label;
use mcrs_minecraft_network::EndReason;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisconnectCause {
    PeerClosed,
    SocketFailed,
    MalformedFrame,
    MalformedPacket,
    OverBudget,
    NotTranslated,
    TimedOut,
    UnexpectedKeepAlive,
    Stalled,
    Overflow,
    Flood,
    IllegalMove,
    Internal,
}

impl Label<13> for DisconnectCause {
    const ALL: [Self; 13] = [
        Self::PeerClosed,
        Self::SocketFailed,
        Self::MalformedFrame,
        Self::MalformedPacket,
        Self::OverBudget,
        Self::NotTranslated,
        Self::TimedOut,
        Self::UnexpectedKeepAlive,
        Self::Stalled,
        Self::Overflow,
        Self::Flood,
        Self::IllegalMove,
        Self::Internal,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::PeerClosed => "peer_closed",
            Self::SocketFailed => "socket_failed",
            Self::MalformedFrame => "malformed_frame",
            Self::MalformedPacket => "malformed_packet",
            Self::OverBudget => "over_budget",
            Self::NotTranslated => "not_translated",
            Self::TimedOut => "timed_out",
            Self::UnexpectedKeepAlive => "unexpected_keep_alive",
            Self::Stalled => "stalled",
            Self::Overflow => "overflow",
            Self::Flood => "flood",
            Self::IllegalMove => "illegal_move",
            Self::Internal => "internal",
        }
    }
}

impl From<EndReason> for DisconnectCause {
    fn from(end: EndReason) -> Self {
        match end {
            EndReason::PeerClosed => Self::PeerClosed,
            EndReason::Io(_) => Self::SocketFailed,
            EndReason::Frame(_) => Self::MalformedFrame,
            EndReason::Budget(_) => Self::OverBudget,
            EndReason::Transform(_) => Self::NotTranslated,
            EndReason::Timeout => Self::TimedOut,
            EndReason::UnexpectedKeepAlive => Self::UnexpectedKeepAlive,
            EndReason::Stalled => Self::Stalled,
            _ => Self::Internal,
        }
    }
}
