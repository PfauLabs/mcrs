use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_network::EndReason;

pub(crate) fn cause_of(end: EndReason) -> DisconnectCause {
    match end {
        EndReason::PeerClosed => DisconnectCause::PeerClosed,
        EndReason::Io(_) => DisconnectCause::SocketFailed,
        EndReason::Frame(_) => DisconnectCause::MalformedFrame,
        EndReason::Budget(_) => DisconnectCause::OverBudget,
        EndReason::Transform(_) => DisconnectCause::NotTranslated,
        EndReason::Timeout => DisconnectCause::TimedOut,
        EndReason::UnexpectedKeepAlive => DisconnectCause::UnexpectedKeepAlive,
        EndReason::Stalled => DisconnectCause::Stalled,
        _ => DisconnectCause::Internal,
    }
}
