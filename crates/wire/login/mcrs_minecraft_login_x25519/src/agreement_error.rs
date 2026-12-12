use core::error::Error;
use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AgreementError {
    ZeroSecret,
}

impl fmt::Display for AgreementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroSecret => formatter.write_str("the key agreement gave an all-zero secret"),
        }
    }
}

impl Error for AgreementError {}
