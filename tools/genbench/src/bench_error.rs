use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

use mcrs_minecraft_region_file::RegionError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BenchError {
    #[error("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[error("{program} does not start: {source}")]
    Start { program: String, source: io::Error },
    #[error("the release build of mcrs failed")]
    Build,
    #[error("cargo reports no executable for mcrs")]
    NoExecutable,
    #[error("no free port: {0}")]
    NoPort(io::Error),
    #[error("the server has no console")]
    NoConsole,
    #[error("the console does not take a command: {0}")]
    Console(io::Error),
    #[error("the state of the server process is not known: {0}")]
    Process(io::Error),
    #[error("the server exited early: {0}")]
    ExitedEarly(ExitStatus),
    #[error("the server does not answer a status ping")]
    NoStatus,
    #[error("the world has no overworld region folder")]
    NoRegionFolder,
    #[error(transparent)]
    Region(#[from] RegionError),
    #[error("the report is not written: {0}")]
    Report(serde_json::Error),
}

impl BenchError {
    pub fn file(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::File { path, source }
    }
}
