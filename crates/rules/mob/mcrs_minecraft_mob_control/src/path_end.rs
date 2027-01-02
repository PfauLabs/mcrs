#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PathEnd {
    Done,
    Stuck,
    TimedOut,
}
