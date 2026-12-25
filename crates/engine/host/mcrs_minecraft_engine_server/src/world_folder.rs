use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldFolder {
    Save(PathBuf),
    ReadOnly(PathBuf),
}
