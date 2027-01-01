use mcrs_minecraft_protocol::{Decode, Encode, Error, ErrorKind, Result, VarInt};
use mcrs_minecraft_wire::Sink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatTypeId(pub u32);

impl Encode for ChatTypeId {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        let value = i32::try_from(self.0.saturating_add(1))
            .map_err(|_| Error::invalid("chat type id out of range"))?;
        VarInt(value).encode(out)
    }
}

impl<'a> Decode<'a> for ChatTypeId {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        match VarInt::decode(r)?.0 {
            value if value > 0 => Ok(Self(value.unsigned_abs() - 1)),
            0 => Err(Error::invalid(
                "an inline chat type has no specified network form",
            )),
            other => Err(ErrorKind::OutOfRange {
                what: "chat type",
                value: other,
            }
            .into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackedSignature<'a> {
    Full(&'a [u8; 256]),
    Cached(u32),
}

impl Encode for PackedSignature<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            PackedSignature::Full(signature) => {
                VarInt(0).encode(out)?;
                signature.encode(out)
            }
            PackedSignature::Cached(id) => {
                let value = i32::try_from(id.saturating_add(1))
                    .map_err(|_| Error::invalid("signature cache id out of range"))?;
                VarInt(value).encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for PackedSignature<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        match VarInt::decode(r)?.0 {
            0 => Ok(PackedSignature::Full(Decode::decode(r)?)),
            value if value > 0 => Ok(PackedSignature::Cached(value.unsigned_abs() - 1)),
            other => Err(ErrorKind::OutOfRange {
                what: "signature cache id",
                value: other,
            }
            .into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterMask {
    PassThrough,
    FullyFiltered,
    PartiallyFiltered(Vec<u8>),
}

impl FilterMask {
    pub fn hides(&self, index: usize) -> bool {
        match self {
            FilterMask::PassThrough => false,
            FilterMask::FullyFiltered => true,
            FilterMask::PartiallyFiltered(bits) => bits
                .get(index / 8)
                .is_some_and(|byte| byte & (1 << (index % 8)) != 0),
        }
    }
}

impl Encode for FilterMask {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            FilterMask::PassThrough => VarInt(0).encode(out),
            FilterMask::FullyFiltered => VarInt(1).encode(out),
            FilterMask::PartiallyFiltered(bits) => {
                VarInt(2).encode(out)?;
                bits.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for FilterMask {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        match VarInt::decode(r)?.0 {
            0 => Ok(FilterMask::PassThrough),
            1 => Ok(FilterMask::FullyFiltered),
            2 => Ok(FilterMask::PartiallyFiltered(Decode::decode(r)?)),
            other => Err(ErrorKind::UnknownTag {
                ty: "FilterMask",
                tag: other,
            }
            .into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub enum CompletionAction {
    Add,
    Remove,
    Set,
}
