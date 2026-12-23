use mcrs_metrics::labels;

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
