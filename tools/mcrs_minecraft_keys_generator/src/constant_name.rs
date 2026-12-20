use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;

use crate::error::KeysError;

const NAMESPACE: &str = "minecraft:";

const PREFIXES: [(&str, &str); 2] = [("minecraft", ""), ("brigadier", "BRIGADIER_")];

const WORDS: [(&str, &str); 3] = [("5", "FIVE"), ("11", "ELEVEN"), ("13", "THIRTEEN")];

pub(crate) fn identity(registry: &str) -> Result<String, KeysError> {
    let location = location(registry, registry)?;
    let path = location.as_str().strip_prefix(NAMESPACE).ok_or_else(|| {
        KeysError::NotMinecraftRegistry {
            registry: registry.to_owned(),
        }
    })?;
    let module = path
        .strip_prefix("worldgen/")
        .unwrap_or(path)
        .replace('/', "_");
    let valid = module.starts_with(|first: char| first.is_ascii_lowercase())
        && module
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        return Err(KeysError::NoModuleName {
            registry: registry.to_owned(),
        });
    }
    Ok(module)
}

fn location(context: &str, name: &str) -> Result<ResourceLocationBuf, KeysError> {
    let location = ResourceLocationBuf::read(name).map_err(|source| KeysError::BadLocation {
        context: context.to_owned(),
        source,
    })?;
    if location.as_str() != name {
        return Err(KeysError::LocationNotNormal {
            context: context.to_owned(),
            name: name.to_owned(),
        });
    }
    Ok(location)
}

pub(crate) fn constant(registry: &str, name: &str) -> Result<String, KeysError> {
    let location = location(registry, name)?;
    let (namespace, path) = (location.namespace(), location.path());
    let Some((_, prefix)) = PREFIXES.iter().find(|(known, _)| *known == namespace) else {
        return Err(KeysError::NoConstantNamespace {
            registry: registry.to_owned(),
            name: name.to_owned(),
            namespace: namespace.to_owned(),
        });
    };
    let word = WORDS
        .iter()
        .find(|(word, _)| namespace == "minecraft" && *word == path);
    let body = match word {
        Some((_, word)) => (*word).to_owned(),
        None => path
            .chars()
            .map(|c| match c {
                'a'..='z' => Ok(c.to_ascii_uppercase()),
                '0'..='9' | '_' => Ok(c),
                '/' | '.' | '-' => Ok('_'),
                character => Err(KeysError::NoConstantCharacter {
                    registry: registry.to_owned(),
                    name: name.to_owned(),
                    character,
                }),
            })
            .collect::<Result<String, KeysError>>()?,
    };
    let constant = format!("{prefix}{body}");
    if !constant.starts_with(|first: char| first.is_ascii_uppercase()) {
        return Err(KeysError::NoConstantStart {
            registry: registry.to_owned(),
            name: name.to_owned(),
        });
    }
    Ok(constant)
}

pub(crate) fn constants<'n>(
    registry: &str,
    names: impl Iterator<Item = &'n str>,
    reserved: &[&str],
) -> Result<Vec<(String, &'n str)>, KeysError> {
    let mut seen: BTreeMap<String, &str> = reserved
        .iter()
        .map(|reserved| ((*reserved).to_owned(), *reserved))
        .collect();
    let mut constants = Vec::new();
    for name in names {
        let constant = constant(registry, name)?;
        if let Some(other) = seen.insert(constant.clone(), name) {
            return Err(KeysError::ConstantTwice {
                registry: registry.to_owned(),
                first: other.to_owned(),
                second: name.to_owned(),
                constant,
            });
        }
        constants.push((constant, name));
    }
    Ok(constants)
}

pub(crate) fn variant(constant: &str) -> String {
    constant
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_string() + &chars.as_str().to_ascii_lowercase())
                .unwrap_or_default()
        })
        .collect()
}

pub fn key_variants(registry: &str, keys: &[String]) -> Result<Vec<String>, KeysError> {
    Ok(constants(registry, keys.iter().map(String::as_str), &[])?
        .into_iter()
        .map(|(constant, _)| variant(&constant))
        .collect())
}
