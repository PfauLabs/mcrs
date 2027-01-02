use mcrs_minecraft_captures::CaptureError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum FixtureError {
    #[error("{0}")]
    Capture(#[from] CaptureError),
    #[error("fixture {name} has no output {file}; its outputs are {}", .outputs.join(", "))]
    NoSuchFile {
        name: String,
        file: String,
        outputs: Vec<String>,
    },
    #[error("fixture {name} has no output that matches a pattern")]
    NoPattern { name: String },
    #[error("{path}: expected a {expected} dump, found {found}")]
    WrongMagic {
        path: String,
        expected: String,
        found: String,
    },
    #[error("{path}: oracle format version {found}, this reader takes {expected}")]
    WrongFormat {
        path: String,
        expected: u32,
        found: u32,
    },
    #[error("{path}: dumped at world version {found}, the corpus is at {expected}")]
    WrongWorldVersion {
        path: String,
        expected: i32,
        found: i32,
    },
    #[error("{path}: {len} bytes cannot hold the {header}-byte dump header")]
    ShortHeader {
        path: String,
        len: usize,
        header: usize,
    },
}
