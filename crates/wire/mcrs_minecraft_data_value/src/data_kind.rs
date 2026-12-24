#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    Null,
    Bool,
    Number,
    String,
    List,
    Map,
}
