use std::fmt;
use std::io::Write;

use serde::de::{Error as _, MapAccess, SeqAccess, Visitor, value};
use serde::{Deserialize, Deserializer, Serialize};

use mcrs_minecraft_codec::BoundedString;
use mcrs_minecraft_wire::{Decode, Encode};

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

fn check_property_name(name: &str) -> Result<(), ProfileError<'_>> {
    Ok(BoundedString::<64>::check(name)?)
}

pub fn check_properties(properties: &[Property]) -> Result<(), ProfileError<'_>> {
    for property in properties {
        check_property_name(&property.name)?;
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
    struct PropertiesVisitor;

    impl<'de> Visitor<'de> for PropertiesVisitor {
        type Value = Vec<Property>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list of properties or a map of values by name")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            let properties = Vec::<Property>::deserialize(value::SeqAccessDeserializer::new(seq))?;
            check_properties(&properties).map_err(A::Error::custom)?;
            Ok(grouped_by_name(properties))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut properties = Vec::new();
            let mut names = 0;
            while let Some((name, values)) = map.next_entry::<String, Vec<String>>()? {
                names += 1;
                if names > MAX_PROPERTIES {
                    return Err(A::Error::custom(format_args!(
                        "Cannot have more than {MAX_PROPERTIES} properties, but was {names}"
                    )));
                }
                if values.is_empty() {
                    continue;
                }
                check_property_name(&name).map_err(A::Error::custom)?;
                let count = properties.len().saturating_add(values.len());
                if count > MAX_PROPERTIES {
                    return Err(A::Error::custom(ProfileError::TooManyProperties(count)));
                }
                properties.extend(values.into_iter().map(|value| Property {
                    name: name.clone(),
                    value,
                    signature: None,
                }));
            }
            check_properties(&properties).map_err(A::Error::custom)?;
            Ok(grouped_by_name(properties))
        }
    }

    d.deserialize_any(PropertiesVisitor)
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
