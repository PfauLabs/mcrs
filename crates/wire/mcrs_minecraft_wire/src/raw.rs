use std::io::Write;
use std::mem;
use std::ops::{Deref, DerefMut};

use crate::{Decode, Encode, Result};

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct RawBytes<'a>(pub &'a [u8]);

impl<'a> Deref for RawBytes<'a> {
    type Target = &'a [u8];

    fn deref(&self) -> &&'a [u8] {
        &self.0
    }
}

impl DerefMut for RawBytes<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a> From<&'a [u8]> for RawBytes<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        RawBytes(bytes)
    }
}

impl<'a> From<RawBytes<'a>> for &'a [u8] {
    fn from(bytes: RawBytes<'a>) -> Self {
        bytes.0
    }
}

impl Encode for RawBytes<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        Ok(w.write_all(self.0)?)
    }
}

impl<'a> Decode<'a> for RawBytes<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Self(mem::take(r)))
    }
}
