use alloc::vec::Vec;

#[cfg(feature = "wire")]
use mcrs_minecraft_wire::Sink;

use crate::error::{MAX_DEPTH, WriteError};

#[cfg(feature = "wire")]
impl From<crate::error::ReadError> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(error: crate::error::ReadError) -> Self {
        use crate::error::ReadError;
        use mcrs_minecraft_wire::ErrorKind;
        match error {
            ReadError::UnexpectedEnd => ErrorKind::UnexpectedEnd,
            ReadError::TooDeep => ErrorKind::TooDeep {
                max: crate::error::MAX_DEPTH,
            },
            ReadError::NegativeLength(length) => ErrorKind::NegativeLength(length),
            ReadError::UnknownKind(tag) => ErrorKind::UnknownTag {
                ty: "NBT kind",
                tag: tag.into(),
            },
            ReadError::EndRoot => ErrorKind::Invalid("a network NBT tag must not be TAG_End"),
            ReadError::RootKind(_) => {
                ErrorKind::Invalid("the root of a file NBT is not a compound")
            }
            ReadError::EndList(_) => ErrorKind::Invalid("a list of TAG_End has a length above 0"),
            ReadError::TooLarge => ErrorKind::Invalid("an NBT list or compound is too large"),
            ReadError::Text => ErrorKind::InvalidUtf8,
            ReadError::Budget => ErrorKind::Invalid("the network NBT exceeds its budget"),
        }
        .into()
    }
}

#[cfg(feature = "wire")]
impl From<crate::error::MalformedString> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(_: crate::error::MalformedString) -> Self {
        mcrs_minecraft_wire::ErrorKind::InvalidUtf8.into()
    }
}

pub(crate) trait Output {
    fn reserve_bytes(&mut self, additional: usize);
    fn put_bytes(&mut self, bytes: &[u8]);
    fn put_padded<const N: usize>(&mut self, bytes: &[u8; N], len: usize);
}

impl Output for Vec<u8> {
    #[inline(always)]
    fn reserve_bytes(&mut self, additional: usize) {
        self.reserve(additional);
    }

    #[inline(always)]
    fn put_bytes(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }

    #[inline(always)]
    fn put_padded<const N: usize>(&mut self, bytes: &[u8; N], len: usize) {
        let end = self.len() + len;
        self.extend_from_slice(bytes);
        self.truncate(end);
    }
}

#[cfg(feature = "wire")]
pub(crate) struct SinkOutput<'a, S>(pub(crate) &'a mut S);

#[cfg(feature = "wire")]
impl<S: Sink> Output for SinkOutput<'_, S> {
    #[inline]
    fn reserve_bytes(&mut self, _additional: usize) {}

    #[inline]
    fn put_bytes(&mut self, bytes: &[u8]) {
        self.0.put(bytes);
    }

    #[inline(always)]
    fn put_padded<const N: usize>(&mut self, bytes: &[u8; N], len: usize) {
        self.0.put_prefix(bytes, len);
    }
}

#[inline]
pub(crate) fn check_level(level: u32) -> Result<(), WriteError> {
    if level > MAX_DEPTH {
        Err(WriteError::TooDeep)
    } else {
        Ok(())
    }
}

pub(crate) fn check_length(
    out: &mut Vec<u8>,
    start: usize,
    result: Result<(), WriteError>,
) -> Result<(), WriteError> {
    let result = result.and_then(|()| {
        if out.len() - start > i32::MAX as usize {
            Err(WriteError::TooLarge)
        } else {
            Ok(())
        }
    });
    if result.is_err() {
        out.truncate(start);
    }
    result
}

#[inline(always)]
pub(crate) fn count(length: usize) -> Result<[u8; 4], WriteError> {
    i32::try_from(length)
        .map(i32::to_be_bytes)
        .map_err(|_| WriteError::TooLarge)
}

#[inline(always)]
pub(crate) fn array(out: &mut impl Output, bytes: &[u8], size: usize) -> Result<(), WriteError> {
    out.put_bytes(&count(bytes.len() / size)?);
    out.put_bytes(bytes);
    Ok(())
}
