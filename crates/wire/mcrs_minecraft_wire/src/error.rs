use core::fmt;

pub type Result<T, E = Error> = core::result::Result<T, E>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Error {
    pub kind: ErrorKind,
    pub site: Option<&'static Site>,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Site {
    pub owner: &'static str,
    pub field: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    UnexpectedEnd,
    TrailingBytes(usize),
    VarIntTooLong,
    NegativeLength(i32),
    TooLong { len: usize, max: usize },
    InvalidUtf8,
    DuplicateKey,
    TooDeep { max: u32 },
    UnknownTag { ty: &'static str, tag: i32 },
    OutOfRange { what: &'static str, value: i32 },
    Invalid(&'static str),
}

impl Error {
    pub const fn invalid(reason: &'static str) -> Self {
        Self {
            kind: ErrorKind::Invalid(reason),
            site: None,
        }
    }

    pub const fn at(self, site: &'static Site) -> Self {
        match self.site {
            Some(_) => self,
            None => Self {
                kind: self.kind,
                site: Some(site),
            },
        }
    }
}

impl From<ErrorKind> for Error {
    #[inline]
    fn from(kind: ErrorKind) -> Self {
        Self { kind, site: None }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(Site { owner, field }) = self.site {
            write!(f, "`{owner}.{field}`: ")?;
        }
        match self.kind {
            ErrorKind::UnexpectedEnd => f.write_str("the input ends too early"),
            ErrorKind::TrailingBytes(left) => write!(f, "{left} bytes follow the value"),
            ErrorKind::VarIntTooLong => f.write_str("a variable-length integer is too long"),
            ErrorKind::NegativeLength(len) => write!(f, "length {len} is negative"),
            ErrorKind::TooLong { len, max } => {
                write!(f, "length {len} exceeds the maximum {max}")
            }
            ErrorKind::InvalidUtf8 => f.write_str("a text is not valid UTF-8"),
            ErrorKind::DuplicateKey => f.write_str("a key occurs two times"),
            ErrorKind::TooDeep { max } => {
                write!(f, "the value is nested deeper than {max} levels")
            }
            ErrorKind::UnknownTag { ty, tag } => write!(f, "{ty} has no tag {tag}"),
            ErrorKind::OutOfRange { what, value } => write!(f, "{what} {value} is out of range"),
            ErrorKind::Invalid(reason) => f.write_str(reason),
        }
    }
}

impl core::error::Error for Error {}
