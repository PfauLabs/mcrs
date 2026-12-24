use core::error::Error;
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    Encoding,
    Algorithm,
    Numbers,
}

impl fmt::Display for KeyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Encoding => "the public key is not one X.509 encoding",
            Self::Algorithm => "the public key is not an RSA key",
            Self::Numbers => "the modulus and the exponent are not an RSA public key",
        })
    }
}

impl Error for KeyError {}
