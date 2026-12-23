use mcrs_metrics::labels;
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

labels!(DisconnectCause {
    PeerClosed => "peer_closed",
    SocketFailed => "socket_failed",
    MalformedFrame => "malformed_frame",
    MalformedPacket => "malformed_packet",
    OverBudget => "over_budget",
    NotTranslated => "not_translated",
    TimedOut => "timed_out",
    UnexpectedKeepAlive => "unexpected_keep_alive",
    Stalled => "stalled",
    Overflow => "overflow",
    Flood => "flood",
    IllegalMove => "illegal_move",
    Internal => "internal",
});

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
