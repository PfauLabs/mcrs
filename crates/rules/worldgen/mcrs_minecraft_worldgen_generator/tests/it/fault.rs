use std::fmt;

pub struct Fault(String);

pub type Checked<T = ()> = Result<T, Fault>;

impl Fault {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Debug for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<E: fmt::Display> From<E> for Fault {
    fn from(error: E) -> Self {
        Self(error.to_string())
    }
}

pub trait OrFault<T> {
    fn or_fault(self, what: impl fmt::Display) -> Checked<T>;
}

impl<T> OrFault<T> for Option<T> {
    fn or_fault(self, what: impl fmt::Display) -> Checked<T> {
        self.ok_or_else(|| Fault(what.to_string()))
    }
}
