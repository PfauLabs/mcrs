use std::fmt;
use std::io::Write;
use std::marker::PhantomData;

use derive_where::derive_where;
use mcrs_minecraft_resource_id::Id;

use crate::registry_id::{decode_registry_id, encode_registry_id};
use crate::{Decode, Encode, Result};

#[derive_where(Clone, Copy, PartialEq, Eq, Hash)]
pub struct WireId<R> {
    number: u16,
    registry: PhantomData<fn() -> R>,
}

impl<R> WireId<R> {
    pub const fn new(number: u16) -> Self {
        WireId {
            number,
            registry: PhantomData,
        }
    }

    pub const fn number(self) -> u16 {
        self.number
    }
}

impl<R> From<Id<R>> for WireId<R> {
    fn from(id: Id<R>) -> Self {
        WireId::new(id.number())
    }
}

impl<R> fmt::Debug for WireId<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.number)
    }
}

impl<R> Encode for WireId<R> {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_registry_id(self.number, w)
    }
}

impl<R> Decode<'_> for WireId<R> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        decode_registry_id(r).map(WireId::new)
    }
}
