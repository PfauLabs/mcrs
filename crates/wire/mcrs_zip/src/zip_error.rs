#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ZipError {
    #[error("no end of central directory record")]
    NoEndRecord,
    #[error("the central directory lies past the end")]
    DirectoryPastEnd,
    #[error("a central directory record has no readable name")]
    UnreadableRecord,
    #[error("the central directory is truncated")]
    DirectoryTruncated,
    #[error("the central directory has no records")]
    EmptyDirectory,
    #[error("{name} lies past the end")]
    EntryPastEnd { name: String },
    #[error("{name} has no local header")]
    NoLocalHeader { name: String },
    #[error("{name} is truncated")]
    EntryTruncated { name: String },
    #[error("{name}: {source}")]
    Inflate {
        name: String,
        source: std::io::Error,
    },
    #[error("{name} uses compression method {method}")]
    UnknownMethod { name: String, method: u16 },
    #[error("{name} fails its CRC-32")]
    BadChecksum { name: String },
    #[error("{name} is not a plain relative path")]
    UnsafePath { name: String },
    #[error("{name} is in the archive twice")]
    Duplicate { name: String },
    #[error("{name} is both a file and a directory")]
    FileIsDirectory { name: String },
}
