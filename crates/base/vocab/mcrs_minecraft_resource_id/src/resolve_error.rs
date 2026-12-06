use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use core::fmt;

use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveError {
    path: String,
    message: String,
    missing: Option<Box<MissingRef>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingRef {
    pub registry: ResourceLocationBuf,
    pub name: ResourceLocationBuf,
    pub tag: bool,
}

impl ResolveError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            path: String::new(),
            message: message.into(),
            missing: None,
        }
    }

    pub fn missing(missing: MissingRef, message: String) -> Self {
        Self {
            missing: Some(Box::new(missing)),
            ..Self::new(message)
        }
    }

    pub fn missing_ref(&self) -> Option<&MissingRef> {
        self.missing.as_deref()
    }

    pub fn at(self, field: impl fmt::Display) -> Self {
        self.prefixed(field.to_string())
    }

    pub fn at_index(self, index: usize) -> Self {
        self.prefixed(format!("[{index}]"))
    }

    fn prefixed(mut self, segment: String) -> Self {
        self.path = if self.path.is_empty() || self.path.starts_with('[') {
            segment + &self.path
        } else {
            format!("{segment}.{}", self.path)
        };
        self
    }

    pub fn path(&self) -> Option<&str> {
        (!self.path.is_empty()).then_some(self.path.as_str())
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

impl core::error::Error for ResolveError {}

impl From<String> for ResolveError {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}
