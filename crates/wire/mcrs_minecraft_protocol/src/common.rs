use std::borrow::Cow;

use derive_more::Into;
use mcrs_minecraft_nbt::{Budget, END_ID, NetworkTag};
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_text::Text;
use uuid::Uuid;

use crate::RawBytes;
use crate::wire::{decode_count, encode_count};
use mcrs_minecraft_wire::Sink;
use mcrs_minecraft_wire::{Bounded, Decode, Encode};

pub const BRAND_CHANNEL: ResourceLocation<'static> = rl!("minecraft:brand");
const MOD_LIST_CHANNEL: ResourceLocation<'static> = rl!("minecraft:mod_list");

pub const MAX_CLIENTBOUND_PAYLOAD: usize = 0x100000;
pub const MAX_SERVERBOUND_PAYLOAD: usize = 32767;
const MAX_MOD_ENTRIES: usize = 8192;
const MAX_PROPERTIES: usize = 32;
const MAX_PROPERTY_CHARS: usize = 128;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct Brand<'a> {
    pub brand: &'a str,
}

#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct ClientboundRawPayload<'a> {
    pub channel: ResourceLocation<'a>,
    pub data: Bounded<RawBytes<'a>, MAX_CLIENTBOUND_PAYLOAD>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ClientboundPayload<'a> {
    Brand(Brand<'a>),
    Raw(ClientboundRawPayload<'a>),
}

impl Encode for ClientboundPayload<'_> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        match self {
            ClientboundPayload::Brand(brand) => {
                BRAND_CHANNEL.encode(out)?;
                brand.encode(out)
            }
            ClientboundPayload::Raw(raw) => {
                if raw.channel == BRAND_CHANNEL {
                    return Err(mcrs_minecraft_wire::Error::invalid(
                        "the channel is a typed payload",
                    ));
                }
                raw.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for ClientboundPayload<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        let channel = ResourceLocation::decode(r)?;
        if channel == BRAND_CHANNEL {
            return Ok(ClientboundPayload::Brand(Brand::decode(r)?));
        }
        Ok(ClientboundPayload::Raw(ClientboundRawPayload {
            channel,
            data: Decode::decode(r)?,
        }))
    }
}

#[derive(Clone, Debug, Encode, Decode, Into)]
pub struct Disconnect<'a> {
    pub reason: Cow<'a, Text>,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct KeepAlive {
    pub payload: i64,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct Ping {
    pub payload: i32,
}

#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct ServerboundRawPayload<'a> {
    pub channel: ResourceLocation<'a>,
    pub data: Bounded<RawBytes<'a>, MAX_SERVERBOUND_PAYLOAD>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PropertyMap<'a>(pub Vec<(ResourceLocation<'a>, &'a str)>);

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ModList<'a>(pub Vec<(ResourceLocation<'a>, PropertyMap<'a>)>);

impl Encode for PropertyMap<'_> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        encode_count(self.0.len(), MAX_PROPERTIES, out)?;
        for (key, value) in &self.0 {
            key.encode(out)?;
            Bounded::<_, MAX_PROPERTY_CHARS>(*value).encode(out)?;
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for PropertyMap<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        let len = decode_count(r, MAX_PROPERTIES)?;
        let mut pairs = Vec::with_capacity(len);
        for _ in 0..len {
            let key = ResourceLocation::decode(r)?;
            let Bounded(value) = Bounded::<&str, MAX_PROPERTY_CHARS>::decode(r)?;
            pairs.push((key, value));
        }
        Ok(Self(pairs))
    }
}

impl Encode for ModList<'_> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        encode_count(self.0.len(), MAX_MOD_ENTRIES, out)?;
        for (key, properties) in &self.0 {
            key.encode(out)?;
            properties.encode(out)?;
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for ModList<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        let len = decode_count(r, MAX_MOD_ENTRIES)?;
        let mut entries = Vec::with_capacity(len);
        for _ in 0..len {
            entries.push((ResourceLocation::decode(r)?, PropertyMap::decode(r)?));
        }
        Ok(Self(entries))
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ServerboundPayload<'a> {
    Brand(Brand<'a>),
    ModList(ModList<'a>),
    Raw(ServerboundRawPayload<'a>),
}

impl Encode for ServerboundPayload<'_> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        match self {
            ServerboundPayload::Brand(brand) => {
                BRAND_CHANNEL.encode(out)?;
                brand.encode(out)
            }
            ServerboundPayload::ModList(mods) => {
                MOD_LIST_CHANNEL.encode(out)?;
                mods.encode(out)
            }
            ServerboundPayload::Raw(raw) => {
                if raw.channel == BRAND_CHANNEL || raw.channel == MOD_LIST_CHANNEL {
                    return Err(mcrs_minecraft_wire::Error::invalid(
                        "the channel is a typed payload",
                    ));
                }
                raw.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for ServerboundPayload<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        let channel = ResourceLocation::decode(r)?;
        if channel == BRAND_CHANNEL {
            return Ok(ServerboundPayload::Brand(Brand::decode(r)?));
        }
        if channel == MOD_LIST_CHANNEL {
            return Ok(ServerboundPayload::ModList(ModList::decode(r)?));
        }
        Ok(ServerboundPayload::Raw(ServerboundRawPayload {
            channel,
            data: Decode::decode(r)?,
        }))
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct Pong {
    pub payload: i32,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Encode, Decode)]
pub struct ResourcePack {
    pub id: Uuid,
    pub status: ResourcePackStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum ResourcePackStatus {
    SuccessfullyLoaded,
    Declined,
    FailedDownload,
    Accepted,
    Downloaded,
    InvalidUrl,
    FailedReload,
    Discarded,
}

const MAX_CLICK_PAYLOAD: usize = 65536;

#[derive(Clone, PartialEq, Debug)]
pub struct CustomClickAction<'a> {
    pub id: ResourceLocation<'a>,
    pub payload: Option<NetworkTag<'a>>,
}

impl Encode for CustomClickAction<'_> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.id.encode(out)?;
        let body = self
            .payload
            .map_or(&[END_ID][..], |payload| payload.as_bytes());
        if body.len() > MAX_CLICK_PAYLOAD {
            return Err(mcrs_minecraft_wire::ErrorKind::TooLong {
                len: body.len(),
                max: MAX_CLICK_PAYLOAD,
            }
            .into());
        }
        body.encode(out)
    }
}

impl<'a> Decode<'a> for CustomClickAction<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        let id = ResourceLocation::decode(r)?;
        let Bounded(mut body) = Bounded::<&[u8], MAX_CLICK_PAYLOAD>::decode(r)?;
        let payload = NetworkTag::read_optional(&mut body, &mut Budget::unlimited())?;
        if !body.is_empty() {
            return Err(mcrs_minecraft_wire::ErrorKind::TrailingBytes(body.len()).into());
        }
        Ok(Self { id, payload })
    }
}

pub(crate) const MAX_COOKIE_PAYLOAD: usize = 5 * 1024;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct CookieRequest<'a> {
    pub key: ResourceLocation<'a>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode, Into)]
pub struct CookieResponse<'a> {
    pub key: ResourceLocation<'a>,
    pub payload: Option<Bounded<&'a [u8], MAX_COOKIE_PAYLOAD>>,
}

#[cfg(test)]
mod tests {
    use super::{MAX_MOD_ENTRIES, MAX_PROPERTIES, MAX_PROPERTY_CHARS, ModList, PropertyMap};
    use mcrs_minecraft_resource::ResourceLocation;
    use mcrs_minecraft_wire::{Decode, Encode, VarInt};

    fn key(path: &str) -> ResourceLocation<'_> {
        ResourceLocation::read(path).unwrap()
    }

    fn count(n: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        VarInt(n as i32).encode(&mut bytes).unwrap();
        bytes
    }

    fn encoded(value: &impl Encode) -> mcrs_minecraft_wire::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        value.encode(&mut bytes)?;
        Ok(bytes)
    }

    fn property_map_bytes(properties: usize, value: &str) -> Vec<u8> {
        let mut bytes = count(properties);
        for _ in 0..properties {
            "mcrs:commit".encode(&mut bytes).unwrap();
            bytes.extend(count(value.len()));
            bytes.extend_from_slice(value.as_bytes());
        }
        bytes
    }

    fn mod_list_bytes(entries: usize) -> Vec<u8> {
        let mut bytes = count(entries);
        for _ in 0..entries {
            "github.com:andreypfau/mcrs".encode(&mut bytes).unwrap();
            bytes.extend(count(0));
        }
        bytes
    }

    #[test]
    fn a_mod_list_holds_at_most_its_entry_limit() {
        let mut r = &mod_list_bytes(MAX_MOD_ENTRIES)[..];
        assert_eq!(ModList::decode(&mut r).unwrap().0.len(), MAX_MOD_ENTRIES);
        assert!(r.is_empty());
        assert!(ModList::decode(&mut &mod_list_bytes(MAX_MOD_ENTRIES + 1)[..]).is_err());

        let at_limit = ModList(vec![(key("a:b"), PropertyMap::default()); MAX_MOD_ENTRIES]);
        assert!(encoded(&at_limit).is_ok());
        let past = ModList(vec![
            (key("a:b"), PropertyMap::default());
            MAX_MOD_ENTRIES + 1
        ]);
        assert!(encoded(&past).is_err());
    }

    #[test]
    fn a_property_map_holds_at_most_its_property_limit() {
        let mut r = &property_map_bytes(MAX_PROPERTIES, "x")[..];
        assert_eq!(PropertyMap::decode(&mut r).unwrap().0.len(), MAX_PROPERTIES);
        assert!(r.is_empty());
        assert!(
            PropertyMap::decode(&mut &property_map_bytes(MAX_PROPERTIES + 1, "x")[..]).is_err()
        );

        let at_limit = PropertyMap(vec![(key("mcrs:commit"), "x"); MAX_PROPERTIES]);
        assert_eq!(
            encoded(&at_limit).unwrap(),
            property_map_bytes(MAX_PROPERTIES, "x")
        );
        let past = PropertyMap(vec![(key("mcrs:commit"), "x"); MAX_PROPERTIES + 1]);
        assert!(encoded(&past).is_err());
    }

    #[test]
    fn a_property_value_holds_at_most_its_character_limit() {
        let at_limit = "a".repeat(MAX_PROPERTY_CHARS);
        let past = "a".repeat(MAX_PROPERTY_CHARS + 1);
        let bytes = property_map_bytes(1, &at_limit);
        let decoded = PropertyMap::decode(&mut &bytes[..]).unwrap();
        assert_eq!(decoded.0[0].1, at_limit);
        assert_eq!(encoded(&decoded).unwrap(), bytes);
        assert!(PropertyMap::decode(&mut &property_map_bytes(1, &past)[..]).is_err());
        assert!(encoded(&PropertyMap(vec![(key("mcrs:commit"), &past)])).is_err());

        let wide_at_limit = "\u{1F600}".repeat(MAX_PROPERTY_CHARS / 2);
        let wide_past = "\u{1F600}".repeat(MAX_PROPERTY_CHARS / 2 + 1);
        assert!(PropertyMap::decode(&mut &property_map_bytes(1, &wide_at_limit)[..]).is_ok());
        assert!(PropertyMap::decode(&mut &property_map_bytes(1, &wide_past)[..]).is_err());
    }
}
