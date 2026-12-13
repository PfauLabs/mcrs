use crate::outgoing::Outgoing;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    Escape,
    Sent {
        send: Option<Outgoing>,
        history: HistoryChange,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryChange {
    Unchanged,
    Changed,
}
