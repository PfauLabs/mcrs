use std::io::Write;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use mcrs_minecraft_codec::BoundedString;
use mcrs_minecraft_data_value::{DataKind, DataValue};
use mcrs_minecraft_wire::{Bounded, Decode, Encode};

use crate::{MAX_PROPERTIES, ProfileError};

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Property<S = String> {
    pub name: S,
    pub value: S,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<S>,
}

pub fn grouped_by_name(properties: Vec<Property>) -> Vec<Property> {
    let firsts: Vec<usize> = properties
        .iter()
        .map(|property| {
            properties
                .iter()
                .take_while(|other| other.name != property.name)
                .count()
        })
        .collect();
    let mut keyed: Vec<(usize, Property)> = firsts.into_iter().zip(properties).collect();
    keyed.sort_by_key(|&(first, _)| first);
    keyed.into_iter().map(|(_, property)| property).collect()
}

pub(crate) fn is_grouped_by_name(properties: &[Property]) -> bool {
    (1..properties.len()).all(|end| match properties.split_at_checked(end) {
        Some((before, [next, ..])) => {
            before.last().is_some_and(|last| last.name == next.name)
                || before.iter().all(|property| property.name != next.name)
        }
        _ => true,
    })
}

pub(crate) fn same_groups(left: &[Property], right: &[Property]) -> bool {
    left.len() == right.len()
        && left.iter().all(|property| {
            let named = |other: &&Property| other.name == property.name;
            left.iter().filter(named).eq(right.iter().filter(named))
        })
}

pub(crate) fn check_properties(properties: &[Property]) -> Result<(), ProfileError<'_>> {
    for property in properties {
        BoundedString::<64>::check(&property.name)?;
        BoundedString::<32767>::check(&property.value)?;
        if let Some(signature) = &property.signature {
            BoundedString::<1024>::check(signature)?;
        }
    }
    if properties.len() > MAX_PROPERTIES {
        return Err(ProfileError::TooManyProperties(properties.len()));
    }
    Ok(())
}

pub(crate) fn properties<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Property>, D::Error> {
    let value = DataValue::deserialize(d)?;
    let properties = if value.as_ref().kind() == DataKind::List {
        value.read::<Vec<Property>, D::Error>()?
    } else {
        let entries = value.as_ref().entries().ok_or_else(|| {
            D::Error::custom("expected a list of properties or a map of values by name")
        })?;
        let mut properties = Vec::new();
        for (index, (name, values)) in entries.enumerate() {
            let names = index.saturating_add(1);
            if names > MAX_PROPERTIES {
                return Err(D::Error::custom(format_args!(
                    "Cannot have more than {MAX_PROPERTIES} properties, but was {names}"
                )));
            }
            let values = values.read::<Vec<String>, D::Error>()?;
            let count = properties.len().saturating_add(values.len());
            if count > MAX_PROPERTIES {
                return Err(D::Error::custom(ProfileError::TooManyProperties(count)));
            }
            properties.extend(values.into_iter().map(|value| Property {
                name: name.to_owned(),
                value,
                signature: None,
            }));
        }
        properties
    };
    check_properties(&properties).map_err(D::Error::custom)?;
    Ok(grouped_by_name(properties))
}

impl<S: Encode> Encode for Property<S> {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        self.name.encode(&mut w)?;
        self.value.encode(&mut w)?;
        self.signature.encode(w)
    }
}

impl<'a, S: Decode<'a>> Decode<'a> for Property<S> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(Property {
            name: S::decode(r)?,
            value: S::decode(r)?,
            signature: Option::decode(r)?,
        })
    }
}

pub(crate) struct WireProperty<'a> {
    pub(crate) name: Bounded<&'a str, 64>,
    pub(crate) value: Bounded<&'a str, 32767>,
    pub(crate) signature: Option<Bounded<&'a str, 1024>>,
}

impl Encode for WireProperty<'_> {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        self.name.encode(&mut w)?;
        self.value.encode(&mut w)?;
        self.signature.encode(w)
    }
}

impl<'a> Decode<'a> for WireProperty<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(WireProperty {
            name: Bounded::decode(r)?,
            value: Bounded::decode(r)?,
            signature: Option::decode(r)?,
        })
    }
}

pub(crate) fn encode_properties(
    properties: &[Property],
    w: impl Write,
) -> mcrs_minecraft_wire::Result<()> {
    let wire = properties
        .iter()
        .map(|property| WireProperty {
            name: Bounded(&property.name),
            value: Bounded(&property.value),
            signature: property.signature.as_deref().map(Bounded),
        })
        .collect();
    Bounded::<Vec<WireProperty>, MAX_PROPERTIES>(wire).encode(w)
}
