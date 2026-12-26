use std::io;

use mcrs_socket_recv::Backend;
use thiserror::Error;

#[derive(Debug, Error)]
#[error("the {backend} reader cannot run: {source}")]
pub struct ReaderStartError {
    pub backend: Backend,
    pub source: io::Error,
}
