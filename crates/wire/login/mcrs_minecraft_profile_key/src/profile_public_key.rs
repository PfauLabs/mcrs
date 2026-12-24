use alloc::boxed::Box;

use rsa::pkcs1::{ALGORITHM_OID, RsaPublicKeyRef};
use rsa::pkcs8::spki::SubjectPublicKeyInfoRef;
use rsa::{BoxedUint, PublicKey};

use crate::key_error::KeyError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilePublicKey {
    der: Box<[u8]>,
}

impl ProfilePublicKey {
    #[must_use]
    pub fn der(&self) -> &[u8] {
        &self.der
    }
}

impl TryFrom<&[u8]> for ProfilePublicKey {
    type Error = KeyError;

    fn try_from(der: &[u8]) -> Result<Self, KeyError> {
        parse(der)?;
        Ok(Self { der: der.into() })
    }
}

pub(crate) fn parse(der: &[u8]) -> Result<PublicKey, KeyError> {
    let info = SubjectPublicKeyInfoRef::try_from(der).map_err(|_| KeyError::Encoding)?;
    if info.algorithm.oid != ALGORITHM_OID {
        return Err(KeyError::Algorithm);
    }
    let numbers = info
        .subject_public_key
        .as_bytes()
        .ok_or(KeyError::Encoding)?;
    let numbers = RsaPublicKeyRef::try_from(numbers).map_err(|_| KeyError::Encoding)?;
    PublicKey::new_with_size_limits(
        integer(numbers.modulus.as_bytes())?,
        integer(numbers.public_exponent.as_bytes())?,
        1..=PublicKey::MAX_SIZE,
    )
    .map_err(|_| KeyError::Numbers)
}

fn integer(bytes: &[u8]) -> Result<BoxedUint, KeyError> {
    let bits = u32::try_from(bytes.len())
        .ok()
        .and_then(|len| len.checked_mul(8))
        .ok_or(KeyError::Numbers)?;
    BoxedUint::from_be_slice(bytes, bits).map_err(|_| KeyError::Numbers)
}
