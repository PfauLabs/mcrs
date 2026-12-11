#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entries {
    Bare,
    LengthPrefixed,
}
