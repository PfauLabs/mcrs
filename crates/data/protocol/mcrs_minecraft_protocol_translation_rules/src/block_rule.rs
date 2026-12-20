use alloc::string::ToString;

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;

const PROPERTIES: &str = "Properties";
const NAME: &str = "Name";

pub struct FixedProperty {
    pub property: &'static str,
    pub value: &'static str,
}

pub struct MappedValue {
    pub from: &'static str,
    pub to: &'static str,
}

pub struct MappedProperty {
    pub property: &'static str,
    pub default: &'static str,
    pub values: &'static [MappedValue],
}

pub struct BlockRule {
    pub block: &'static str,
    pub dropped: &'static [&'static str],
    pub fixed: &'static [FixedProperty],
    pub mapped: &'static [MappedProperty],
}

pub fn child_mut<'a>(compound: &'a mut NbtCompound, name: &str) -> Option<&'a mut NbtTag> {
    compound
        .child_tags
        .iter_mut()
        .find(|(key, _)| key == name)
        .map(|(_, tag)| tag)
}

pub fn apply_block_rules(compound: &mut NbtCompound, rules: &[BlockRule]) {
    let Some(NbtTag::String(name)) = compound.get(NAME) else {
        return;
    };
    let rule = rules
        .binary_search_by_key(&name.as_str(), |rule| rule.block)
        .ok()
        .and_then(|at| rules.get(at));
    if let Some(rule) = rule {
        apply_rule(compound, rule);
    }
}

pub fn apply_rule(compound: &mut NbtCompound, rule: &BlockRule) {
    let mut values = match child_mut(compound, PROPERTIES) {
        Some(NbtTag::Compound(values)) => core::mem::replace(values, NbtCompound::new()),
        _ => NbtCompound::new(),
    };
    values
        .child_tags
        .retain(|(key, _)| !rule.dropped.contains(&key.as_str()));
    for property in rule.mapped {
        let current = match values.get(property.property) {
            Some(NbtTag::String(value)) => value.as_str(),
            _ => property.default,
        };
        let mapped = property
            .values
            .iter()
            .find(|row| row.from == current)
            .map(|row| row.to);
        if let Some(value) = mapped {
            values.put_string(property.property, value.to_string());
        }
    }
    for fixed in rule.fixed {
        values.put_string(fixed.property, fixed.value.to_string());
    }
    if !values.is_empty() {
        compound.put(PROPERTIES, NbtTag::Compound(values));
    }
}
