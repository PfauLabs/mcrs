use core::error::Error;
use core::fmt;

use serde::ser;

#[derive(Debug)]
pub(crate) struct Unhashable;

impl fmt::Display for Unhashable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the value has no node of the saved form")
    }
}

impl Error for Unhashable {}

impl ser::Error for Unhashable {
    fn custom<T: fmt::Display>(_message: T) -> Self {
        Self
    }
}
