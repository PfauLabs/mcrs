#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no ancestor of the working directory holds assets/minecraft/version.json")]
    NoWorkspace,
    #[error("unknown fixture {name}; known fixtures: {}", .known.join(", "))]
    Unknown { name: String, known: Vec<String> },
    #[error(
        "fixture {name} is not recorded in {}; run cargo run -p mcrs_minecraft_update -- recapture {name}",
        crate::MANIFEST
    )]
    NotCaptured { name: String },
    #[error(
        "fixture {name} was captured at {recorded} but the corpus is {corpus}; run cargo run -p mcrs_minecraft_update -- recapture {name}"
    )]
    OtherVersion {
        name: String,
        recorded: String,
        corpus: String,
    },
    #[error("{path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("{path}: the file is not UTF-8 text")]
    NotText { path: String },
    #[error("fixture {name} is not a single file; its outputs are {}", .outputs.join(", "))]
    NotOneFile { name: String, outputs: Vec<String> },
    #[error("fixture {name}: an output must name exactly one of file and pattern")]
    OutputFiles { name: String },
    #[error("{path}: {message}")]
    Malformed { path: String, message: String },
}
