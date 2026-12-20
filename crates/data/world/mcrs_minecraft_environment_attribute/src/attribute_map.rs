use std::collections::BTreeMap;
use std::fmt;

use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::attribute_table::info;
use crate::attribute_value::{AttributeValue, PlainValue};
use crate::kind::AttributeType;
use crate::operation::{Argument, ArgumentKind};
use crate::read_error::AttributeReadError;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_modifier::Operation;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AttributeError {
    #[error("unknown environment attribute `{0}`")]
    UnknownAttribute(String),
    #[error("`{attribute}`: {reason}")]
    Refused {
        attribute: &'static str,
        reason: AttributeReadError,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModifierEntry {
    pub modifier: Operation,
    pub argument: Argument,
}

impl ModifierEntry {
    #[must_use]
    pub fn apply(&self, subject: AttributeValue) -> AttributeValue {
        match self.argument.apply(self.modifier, &subject) {
            Some(value) => value,
            None => subject,
        }
    }

    #[must_use]
    pub fn apply_plain(&self, subject: PlainValue) -> PlainValue {
        self.argument
            .plain()
            .and_then(|argument| argument.apply(self.modifier, subject))
            .unwrap_or(subject)
    }
}

pub(crate) fn check_range(
    attribute: EnvironmentAttribute,
    value: &AttributeValue,
) -> Result<(), AttributeReadError> {
    match (value, info(attribute).range) {
        (AttributeValue::Plain(PlainValue::Float(value)), Some(range))
            if !range.contains(*value) =>
        {
            Err(AttributeReadError::OutOfRange {
                value: *value,
                min: range.min,
                max: range.max,
            })
        }
        _ => Ok(()),
    }
}

pub fn read_argument(
    attribute: EnvironmentAttribute,
    modifier: Operation,
    tag: &NbtTag,
) -> Result<Argument, AttributeReadError> {
    let kind: AttributeType = info(attribute).kind;
    let argument_kind = ArgumentKind::of(modifier, kind)
        .ok_or(AttributeReadError::ModifierMismatch(modifier.name()))?;
    let argument = Argument::read(argument_kind, tag)?;
    if let (Operation::Override, Argument::Value(value)) = (modifier, &argument) {
        check_range(attribute, value)?;
    }
    Ok(argument)
}

fn read_entry(
    attribute: EnvironmentAttribute,
    tag: &NbtTag,
) -> Result<ModifierEntry, AttributeReadError> {
    let kind = info(attribute).kind;
    if let Ok(value) = AttributeValue::read(kind, tag) {
        check_range(attribute, &value)?;
        return Ok(ModifierEntry {
            modifier: Operation::Override,
            argument: Argument::Value(value),
        });
    }
    let NbtTag::Compound(fields) = tag else {
        return Err(AttributeReadError::ExpectedValueOrModifier(format!(
            "{kind:?}"
        )));
    };
    let modifier: Operation = match fields.get("modifier") {
        Some(NbtTag::String(name)) => Operation::from_name(name)
            .ok_or_else(|| AttributeReadError::UnknownModifier(name.clone()))?,
        Some(_) => return Err(AttributeReadError::ModifierNotString),
        None => return Err(AttributeReadError::Missing("modifier")),
    };
    let argument = fields
        .get("argument")
        .ok_or(AttributeReadError::Missing("argument"))?;
    Ok(ModifierEntry {
        modifier,
        argument: read_argument(attribute, modifier, argument)?,
    })
}

impl Serialize for ModifierEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.modifier {
            Operation::Override => self.argument.serialize(serializer),
            modifier => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("argument", &self.argument)?;
                map.serialize_entry("modifier", modifier.name())?;
                map.end()
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModifierMap(BTreeMap<EnvironmentAttribute, ModifierEntry>);

impl ModifierMap {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn get(&self, attribute: EnvironmentAttribute) -> Option<&ModifierEntry> {
        self.0.get(&attribute)
    }

    pub fn iter(&self) -> impl Iterator<Item = (EnvironmentAttribute, &ModifierEntry)> {
        self.0.iter().map(|(attribute, entry)| (*attribute, entry))
    }

    #[must_use]
    pub fn filter_syncable(&self) -> ModifierMap {
        ModifierMap(
            self.0
                .iter()
                .filter(|(attribute, _)| info(**attribute).syncable)
                .map(|(attribute, entry)| (*attribute, entry.clone()))
                .collect(),
        )
    }

    pub fn modify(
        &mut self,
        id: ResourceLocation<'_>,
        modifier: Operation,
        argument: impl Serialize,
    ) -> Result<(), AttributeError> {
        let attribute = EnvironmentAttribute::get(id)
            .ok_or_else(|| AttributeError::UnknownAttribute(id.to_string()))?;
        let refused = |reason| AttributeError::Refused {
            attribute: attribute.as_static_str(),
            reason,
        };
        let tag = mcrs_minecraft_nbt_serde::to_nbt_tag(&argument)
            .map_err(|error| refused(AttributeReadError::Decode(error.to_string())))?;
        let argument = read_argument(attribute, modifier, &tag).map_err(refused)?;
        self.0
            .insert(attribute, ModifierEntry { modifier, argument });
        Ok(())
    }
}

impl Serialize for ModifierMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut entries: Vec<(&EnvironmentAttribute, &ModifierEntry)> = self.0.iter().collect();
        entries.sort_by_key(|(attribute, _)| attribute.as_static_str());
        serializer.collect_map(entries)
    }
}

impl<'de> Deserialize<'de> for ModifierMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MapVisitor;

        impl<'de> Visitor<'de> for MapVisitor {
            type Value = ModifierMap;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map from environment attribute ids to values or modifiers")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ModifierMap, A::Error> {
                let mut entries = BTreeMap::new();
                while let Some(attribute) = map.next_key::<EnvironmentAttribute>()? {
                    let tag: NbtTag = map.next_value()?;
                    let entry = read_entry(attribute, &tag).map_err(|message| {
                        de::Error::custom(format!("{}: {message}", attribute.as_static_str()))
                    })?;
                    if entries.insert(attribute, entry).is_some() {
                        return Err(de::Error::custom(format!(
                            "duplicate attribute `{}`",
                            attribute.as_static_str()
                        )));
                    }
                }
                Ok(ModifierMap(entries))
            }
        }

        deserializer.deserialize_map(MapVisitor)
    }
}
