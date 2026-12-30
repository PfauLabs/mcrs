use crate::Disconnect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Forward,
    Drop,
    Disconnect(Disconnect),
}
