use std::fmt;

use mcrs_minecraft_nbt::Error;
use serde::de;

#[derive(Debug)]
enum Segment {
    Key(String),
    Index(usize),
}

#[derive(Debug)]
pub(crate) struct ReadError {
    path: Vec<Segment>,
    message: String,
}

impl ReadError {
    pub(crate) fn at_key(mut self, key: String) -> Self {
        self.path.push(Segment::Key(key));
        self
    }

    pub(crate) fn at_index(mut self, index: usize) -> Self {
        self.path.push(Segment::Index(index));
        self
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (depth, segment) in self.path.iter().rev().enumerate() {
            match segment {
                Segment::Key(key) if depth == 0 => f.write_str(key)?,
                Segment::Key(key) => write!(f, ".{key}")?,
                Segment::Index(index) => write!(f, "[{index}]")?,
            }
        }
        if !self.path.is_empty() {
            f.write_str(": ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for ReadError {}

impl de::Error for ReadError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self {
            path: Vec::new(),
            message: message.to_string(),
        }
    }
}

impl From<Error> for ReadError {
    fn from(error: Error) -> Self {
        match error {
            Error::SerdeError(message) => Self {
                path: Vec::new(),
                message,
            },
            other => de::Error::custom(other),
        }
    }
}
