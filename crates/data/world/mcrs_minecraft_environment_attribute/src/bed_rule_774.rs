use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_modifier::Operation;
use mcrs_minecraft_nbt::{CompoundRef, TagRef};
use serde::Deserialize;

use crate::read_error::AttributeReadError;
use crate::value::BedRuleCondition;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct BedRule774 {
    pub can_sleep: BedRuleCondition,
    pub can_set_spawn: BedRuleCondition,
    #[serde(default)]
    pub explodes: bool,
}

fn decode(tag: TagRef<'_>) -> Result<BedRule774, AttributeReadError> {
    mcrs_minecraft_nbt_serde::from_tag_ref(tag)
        .map_err(|error| AttributeReadError::Decode(error.to_string()))
}

fn read(tag: TagRef<'_>) -> Result<BedRule774, AttributeReadError> {
    if let Ok(rule) = decode(tag) {
        return Ok(rule);
    }
    let TagRef::Compound(fields) = tag else {
        return Err(AttributeReadError::Expected("a bed rule"));
    };
    let modifier = match fields.get("modifier") {
        Some(TagRef::String(name)) => Operation::from_name(&name.as_str())
            .ok_or_else(|| AttributeReadError::UnknownModifier(name.as_str().into_owned()))?,
        Some(_) => return Err(AttributeReadError::ModifierNotString),
        None => return Err(AttributeReadError::Missing("modifier")),
    };
    if modifier != Operation::Override {
        return Err(AttributeReadError::ModifierMismatch(modifier.name()));
    }
    decode(
        fields
            .get("argument")
            .ok_or(AttributeReadError::Missing("argument"))?,
    )
}

pub fn fold_bed_rule_774<'a>(
    layers: impl IntoIterator<Item = impl Into<CompoundRef<'a>>>,
) -> Result<Option<BedRule774>, AttributeReadError> {
    let key = EnvironmentAttribute::GameplayBedRule.as_static_str();
    let mut rule = None;
    for tag in layers.into_iter().filter_map(|layer| layer.into().get(key)) {
        rule = Some(read(tag)?);
    }
    Ok(rule)
}
