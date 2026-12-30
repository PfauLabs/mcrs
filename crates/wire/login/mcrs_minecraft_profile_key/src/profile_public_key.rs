use rsa::pkcs1::{ALGORITHM_OID, RsaPublicKeyRef};
use rsa::pkcs8::spki::SubjectPublicKeyInfoRef;
use rsa::{BoxedUint, PublicKey};

use crate::key_error::KeyError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfilePublicKey<'a> {
    der: &'a [u8],
}

impl<'a> ProfilePublicKey<'a> {
    #[must_use]
    pub fn der(&self) -> &'a [u8] {
        self.der
    }
}

impl<'a> TryFrom<&'a [u8]> for ProfilePublicKey<'a> {
    type Error = KeyError;

    fn try_from(der: &'a [u8]) -> Result<Self, KeyError> {
        parse(der)?;
        Ok(Self { der })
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
        BoxedUint::from_be_slice_vartime(numbers.modulus.as_bytes()),
        BoxedUint::from_be_slice_vartime(numbers.public_exponent.as_bytes()),
        1..=PublicKey::MAX_SIZE,
    )
    .map_err(|_| KeyError::Numbers)
}
