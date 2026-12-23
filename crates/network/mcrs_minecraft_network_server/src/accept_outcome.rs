use mcrs_metrics::{Label, Tally};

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

impl Label<8> for AcceptOutcome {
    const ALL: [Self; 8] = [
        Self::Login,
        Self::Status,
        Self::Refused,
        Self::RateLimited,
        Self::BadProxyHeader,
        Self::Failed,
        Self::TimedOut,
        Self::NotAccepted,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Status => "status",
            Self::Refused => "refused",
            Self::RateLimited => "rate_limited",
            Self::BadProxyHeader => "bad_proxy_header",
            Self::Failed => "failed",
            Self::TimedOut => "timed_out",
            Self::NotAccepted => "not_accepted",
        }
    }
}

pub type AcceptOutcomes = Tally<AcceptOutcome, 8>;
