#![doc = include_str!("../README.md")]
#![warn(
    trivial_casts,
    trivial_numeric_casts,
    unused_lifetimes,
    unused_import_braces,
    unreachable_pub,
    clippy::dbg_macro
)]

extern crate self as mcrs_minecraft_wire;

#[doc(hidden)]
pub mod __private {
    pub use crate::error::{Site, read, write};
    pub use crate::{Decode, Encode, ErrorKind, Result, VarInt};
    #[cfg(feature = "resource")]
    pub use mcrs_minecraft_resource_id::{Resolve, ResolveError};
}

mod bounded;
mod check_len;
mod codec;
mod error;
#[cfg(feature = "resource")]
mod from_wire;
mod hex;
mod nested;
mod raw;
mod registry_id;
mod take;
mod utf16;
mod var_int;
mod var_long;
#[cfg(feature = "resource")]
mod wire_id;

use std::io::Write;

pub use bounded::Bounded;
#[cfg(feature = "voxel")]
pub use codec::BlockStateNumber;
pub use error::{Context, Error, ErrorKind, Result};
#[cfg(feature = "resource")]
pub use from_wire::{BlockStates, FromWire, WireNames};
pub use hex::Hex;
pub use mcrs_minecraft_wire_macros::{Decode, Encode};
pub use nested::{MAX_NESTING, nested};
pub use raw::RawBytes;
pub use registry_id::{decode_registry_id, encode_registry_id};
pub use utf16::{utf16_byte_offset, utf16_len, utf16_position};
pub use var_int::VarInt;
pub use var_long::VarLong;
#[cfg(feature = "resource")]
pub use wire_id::WireId;

pub trait Encode {
    fn encode(&self, w: impl Write) -> Result<()>;

    fn encode_slice(slice: &[Self], mut w: impl Write) -> Result<()>
    where
        Self: Sized,
    {
        for value in slice {
            value.encode(&mut w)?;
        }

        Ok(())
    }
}

pub trait Decode<'a>: Sized {
    fn decode(r: &mut &'a [u8]) -> Result<Self>;
}

pub fn decode_whole<'a, T: Decode<'a>>(body: &'a [u8]) -> Result<T> {
    let mut rest = body;
    let value = T::decode(&mut rest)?;
    match rest.len() {
        0 => Ok(value),
        left => Err(ErrorKind::TrailingBytes(left).into()),
    }
}
