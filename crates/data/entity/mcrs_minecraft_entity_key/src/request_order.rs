use crate::WriterKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RequestOrder {
    Keyed(WriterKey),
    Arrival,
}
