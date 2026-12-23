use mcrs_metrics::{Tally, labels};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptOutcome {
    Login,
    Status,
    Refused,
    RateLimited,
    BadProxyHeader,
    Failed,
    TimedOut,
    NotAccepted,
}

labels!(AcceptOutcome {
    Login => "login",
    Status => "status",
    Refused => "refused",
    RateLimited => "rate_limited",
    BadProxyHeader => "bad_proxy_header",
    Failed => "failed",
    TimedOut => "timed_out",
    NotAccepted => "not_accepted",
});

pub type AcceptOutcomes = Tally<AcceptOutcome, 8>;

pub(crate) fn count(outcomes: &watch::Sender<AcceptOutcomes>, outcome: AcceptOutcome) {
    outcomes.send_modify(|outcomes| outcomes.count(outcome));
}
