use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;

const NAMESPACE: &str = "minecraft:";

const PREFIXES: [(&str, &str); 2] = [("minecraft", ""), ("brigadier", "BRIGADIER_")];

const WORDS: [(&str, &str); 3] = [("5", "FIVE"), ("11", "ELEVEN"), ("13", "THIRTEEN")];

pub(crate) fn identity(registry: &str) -> Result<String, String> {
    let location = location(registry, registry)?;
    let path = location
        .as_str()
        .strip_prefix(NAMESPACE)
        .ok_or_else(|| format!("{registry}: not a registry of the minecraft namespace"))?;
    let module = path
        .strip_prefix("worldgen/")
        .unwrap_or(path)
        .replace('/', "_");
    let valid = module.starts_with(|first: char| first.is_ascii_lowercase())
        && module
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valid {
        return Err(format!("{registry}: no module name can be made of it"));
    }
    Ok(module)
}

fn location(context: &str, name: &str) -> Result<ResourceLocationBuf, String> {
    let location =
        ResourceLocationBuf::read(name).map_err(|error| format!("{context}: {error}"))?;
    if location.as_str() != name {
        return Err(format!(
            "{context}: {name} is not written as namespace:path"
        ));
    }
    Ok(location)
}

pub(crate) fn constant(registry: &str, name: &str) -> Result<String, String> {
    let location = location(registry, name)?;
    let (namespace, path) = (location.namespace(), location.path());
    let Some((_, prefix)) = PREFIXES.iter().find(|(known, _)| *known == namespace) else {
        return Err(format!(
            "{registry}: {name}: no constant for namespace {namespace}"
        ));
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
                _ => Err(format!("{registry}: {name}: no constant for {c:?}")),
            })
            .collect::<Result<String, String>>()?,
    };
    let constant = format!("{prefix}{body}");
    if !constant.starts_with(|first: char| first.is_ascii_uppercase()) {
        return Err(format!(
            "{registry}: {name}: no constant name starts like this"
        ));
    }
    Ok(constant)
}

pub(crate) fn constants<'n>(
    registry: &str,
    names: impl Iterator<Item = &'n str>,
    reserved: &[&str],
) -> Result<Vec<(String, &'n str)>, String> {
    let mut seen: BTreeMap<String, &str> = reserved
        .iter()
        .map(|reserved| ((*reserved).to_owned(), *reserved))
        .collect();
    let mut constants = Vec::new();
    for name in names {
        let constant = constant(registry, name)?;
        if let Some(other) = seen.insert(constant.clone(), name) {
            return Err(format!(
                "{registry}: {other} and {name} are both the constant {constant}"
            ));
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
