use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use serde::Deserializer;
use serde::de::{DeserializeSeed, Error as _, MapAccess, Unexpected, Visitor};

use crate::buffered::Buffered;
use crate::chosen::Chosen;

struct MapEntries;

impl<'de> Visitor<'de> for MapEntries {
    type Value = Vec<(Buffered, Buffered)>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0).min(4096));
        while let Some(entry) = map.next_entry()? {
            entries.push(entry);
        }
        Ok(entries)
    }
}

fn take_text<E: serde::de::Error>(
    entries: &mut Vec<(Buffered, Buffered)>,
    key: &'static str,
    expected: &'static str,
) -> Result<String, E> {
    let (_, text) = entries
        .extract_if(
            ..,
            |(name, _)| matches!(name, Buffered::Str(name) if name == key),
        )
        .next()
        .ok_or_else(|| E::missing_field(key))?;
    let Buffered::Str(text) = text else {
        return Err(E::invalid_type(
            Unexpected::Other("a value that is no text"),
            &expected,
        ));
    };
    Ok(text)
}

#[doc(hidden)]
pub fn read_tagged<'de, D, B>(
    deserializer: D,
    tag: &'static str,
    body: B,
) -> Result<B::Value, D::Error>
where
    D: Deserializer<'de>,
    B: DeserializeSeed<'de>,
{
    let human_readable = deserializer.is_human_readable();
    let mut entries = deserializer.deserialize_map(MapEntries)?;
    let variant = take_text(&mut entries, tag, "a variant name")?;
    if entries
        .iter()
        .any(|(name, _)| matches!(name, Buffered::Str(name) if name == tag))
    {
        return Err(D::Error::duplicate_field(tag));
    }
    body.deserialize(Chosen {
        variant: Cow::Owned(variant),
        body: entries,
        human_readable,
        lifetime: PhantomData,
    })
    .map_err(D::Error::custom)
}

#[doc(hidden)]
pub fn read<'de, D, B>(
    deserializer: D,
    key: &'static str,
    registry: ResourceLocation<'static>,
    variant: fn(&str) -> Option<&'static str>,
    is_known: fn(&str) -> bool,
    body: B,
) -> Result<B::Value, D::Error>
where
    D: Deserializer<'de>,
    B: DeserializeSeed<'de>,
{
    let human_readable = deserializer.is_human_readable();
    let mut entries = deserializer.deserialize_map(MapEntries)?;
    let text = take_text(&mut entries, key, "a registry entry name")?;
    let location = ResourceLocationBuf::read(&text).map_err(D::Error::custom)?;
    if let Some(variant) = variant(location.as_str()) {
        return body
            .deserialize(Chosen {
                variant: Cow::Borrowed(variant),
                body: entries,
                human_readable,
                lifetime: PhantomData,
            })
            .map_err(D::Error::custom);
    }
    Err(if is_known(location.as_str()) {
        D::Error::custom(format_args!("{location} is not supported by {registry}"))
    } else {
        D::Error::custom(format_args!(
            "Unknown registry key in ResourceKey[minecraft:root / {registry}]: {location}"
        ))
    })
}
