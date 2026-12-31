use std::io::Write;

use crate::take::take;
use crate::{Decode, Encode, ErrorKind, Result};

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
#[repr(transparent)]
pub struct VarLong(pub i64);

impl From<i64> for VarLong {
    fn from(value: i64) -> Self {
        VarLong(value)
    }
}

impl From<VarLong> for i64 {
    fn from(value: VarLong) -> Self {
        value.0
    }
}

impl VarLong {
    pub const MAX_SIZE: usize = 10;

    pub fn written_size(self) -> usize {
        match self.0 {
            0 => 1,
            n => (63 - n.leading_zeros() as usize) / 7 + 1,
        }
    }
}

impl Encode for VarLong {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let mut val = self.0 as u64;
        while val >= 0x80 {
            w.write_all(&[val as u8 | 0x80])?;
            val >>= 7;
        }
        w.write_all(&[val as u8])?;
        Ok(())
    }
}

impl Decode<'_> for VarLong {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let mut val = 0;
        for i in 0..Self::MAX_SIZE {
            let [byte] = take(r)?;
            if i == Self::MAX_SIZE - 1 && (byte & 0b0111_1110 != 0) {
                return Err(ErrorKind::VarIntTooLong.into());
            }
            val |= (i64::from(byte) & 0b01111111) << (i * 7);
            if byte & 0b10000000 == 0 {
                return Ok(VarLong(val));
            }
        }
        Err(ErrorKind::VarIntTooLong.into())
    }
}
