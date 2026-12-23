use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use thiserror::Error;

#[derive(Clone)]
pub struct GuardTokens {
    keyed: Hmac<Sha256>,
    macs: Box<[[u8; 32]]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GuardTokensError {
    #[error("BungeeCord forwarding needs at least one BungeeGuard token")]
    NoToken,
    #[error("a BungeeGuard token is empty")]
    EmptyToken,
}

impl fmt::Debug for GuardTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GuardTokens({})", self.macs.len())
    }
}

impl GuardTokens {
    pub fn new(
        tokens: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, GuardTokensError> {
        let key: [u8; 64] = rand::random();
        let keyed = Hmac::<Sha256>::new(&key.into());
        let macs = tokens
            .into_iter()
            .map(|token| match token.as_ref() {
                "" => Err(GuardTokensError::EmptyToken),
                token => Ok(keyed
                    .clone()
                    .chain_update(token)
                    .finalize()
                    .into_bytes()
                    .into()),
            })
            .collect::<Result<Box<[_]>, _>>()?;
        if macs.is_empty() {
            return Err(GuardTokensError::NoToken);
        }
        Ok(Self { keyed, macs })
    }

    pub(crate) fn accept(&self, sent: &str) -> bool {
        let sent = self.keyed.clone().chain_update(sent);
        self.macs.iter().fold(false, |accepted, mac| {
            accepted | sent.clone().verify_slice(mac).is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fwd_cfg_003_no_token_or_an_empty_token_is_a_configuration_error() {
        let cases: [(&[&str], GuardTokensError); 3] = [
            (&[], GuardTokensError::NoToken),
            (&[""], GuardTokensError::EmptyToken),
            (&["first-token", ""], GuardTokensError::EmptyToken),
        ];
        for (tokens, error) in cases {
            assert_eq!(GuardTokens::new(tokens).err(), Some(error), "{tokens:?}");
        }
    }
}
