use core::fmt;
use std::io::Write;

use bytes::Bytes;
use mcrs_minecraft_wire::{Decode, Encode, VarInt};

use crate::Property;
use crate::property::encode_properties;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ProfileProperties(Bytes);

impl ProfileProperties {
    pub fn encode(properties: &[Property]) -> mcrs_minecraft_wire::Result<Self> {
        let mut bytes = Vec::new();
        encode_properties(properties, &mut bytes)?;
        Ok(Self(bytes.into_boxed_slice().into()))
    }

    pub fn iter(&self) -> impl Iterator<Item = Property<&str>> {
        let mut rest = self.as_bytes();
        let count = VarInt::decode(&mut rest).map_or(0, |count| count.0);
        (0..count).map_while(move |_| Property::decode(&mut rest).ok())
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Default for ProfileProperties {
    fn default() -> Self {
        Self(Bytes::from_static(&[0]))
    }
}

impl fmt::Debug for ProfileProperties {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl Encode for ProfileProperties {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        Ok(w.write_all(self.as_bytes())?)
    }
}
