use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;

const NAMESPACE: &str = "minecraft:";

const PREFIXES: [(&str, &str); 2] = [("minecraft", ""), ("brigadier", "BRIGADIER_")];

const WORDS: [(&str, &str); 3] = [("5", "FIVE"), ("11", "ELEVEN"), ("13", "THIRTEEN")];

pub fn identity(registry: &str) -> Result<String, String> {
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

pub fn constant(registry: &str, name: &str) -> Result<String, String> {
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

pub fn constants<'n>(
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

pub fn variant(constant: &str) -> String {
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

#[cfg(test)]
mod tests {
    use crate::key_fixture::{BLOCK, Refusal, assert_refused, constants, generated};

    #[test]
    fn digit_names_take_their_word() {
        let files = generated(
            &[(
                "minecraft:command_argument_type",
                &[("brigadier:bool", 0), ("minecraft:entity", 1)],
            )],
            &[(
                "minecraft:jukebox_song",
                &[
                    "minecraft:11",
                    "minecraft:13",
                    "minecraft:5",
                    "minecraft:music.overworld.forest",
                    "minecraft:music_disc_5",
                ],
            )],
        )
        .unwrap();

        assert_eq!(
            constants(&files, "src/jukebox_song_keys.rs"),
            [
                "ELEVEN",
                "THIRTEEN",
                "FIVE",
                "MUSIC_OVERWORLD_FOREST",
                "MUSIC_DISC_5"
            ]
        );
        assert_eq!(
            constants(&files, "src/command_argument_type.rs"),
            ["BRIGADIER_BOOL", "ENTITY"]
        );
        assert!(
            files["src/jukebox_song_keys.rs"].contains("ResourceKey::new(rl!(\"minecraft:5\"))"),
            "{}",
            files["src/jukebox_song_keys.rs"]
        );
    }

    #[test]
    fn a_constant_collision_stops_generation() {
        let cases: [Refusal; 2] = [
            (
                &[],
                &[(
                    "minecraft:worldgen/biome",
                    &["minecraft:a/b", "minecraft:a_b"],
                )],
                &["minecraft:a/b", "minecraft:a_b"],
            ),
            (
                &[("minecraft:creative_mode_tab", &[("minecraft:entries", 0)])],
                &[],
                &["minecraft:entries", "ENTRIES"],
            ),
        ];
        for (statics, data, expected) in cases {
            assert_refused(generated(statics, data), expected);
        }
    }

    #[test]
    fn an_unmapped_name_stops_generation() {
        let cases: [Refusal; 4] = [
            (
                &[],
                &[("minecraft:worldgen/biome", &["minecraft:7"])],
                &["minecraft:7"],
            ),
            (
                &[],
                &[("minecraft:worldgen/biome", &["minecraft:7up"])],
                &["minecraft:7up"],
            ),
            (
                &[],
                &[("minecraft:worldgen/biome", &["other:x"])],
                &["other:x"],
            ),
            (
                &[("minecraft:creative_mode_tab", &[("other:y", 0)])],
                &[],
                &["other:y"],
            ),
        ];
        for (statics, data, expected) in cases {
            assert_refused(generated(statics, data), expected);
        }
    }

    #[test]
    fn the_same_name_in_two_registries_is_two_constants() {
        let files = generated(
            &[
                ("minecraft:creative_mode_tab", BLOCK),
                (
                    "minecraft:command_argument_type",
                    &[
                        ("minecraft:air", 0),
                        ("minecraft:apple", 1),
                        ("minecraft:stone", 2),
                    ],
                ),
            ],
            &[],
        )
        .unwrap();

        assert_eq!(
            constants(&files, "src/creative_mode_tab.rs"),
            ["AIR", "STONE"]
        );
        assert_eq!(
            constants(&files, "src/command_argument_type.rs"),
            ["AIR", "APPLE", "STONE"]
        );
        assert!(
            files["src/command_argument_type.rs"]
                .contains("pub const AIR: ResourceLocation<'static> = rl!(\"minecraft:air\");")
        );
    }

    #[test]
    fn registries_are_named_from_their_path() {
        let rows = [
            ("minecraft:block", "block", "BLOCK"),
            (
                "minecraft:dimension_type",
                "dimension_type",
                "DIMENSION_TYPE",
            ),
            (
                "minecraft:worldgen/placed_feature",
                "placed_feature",
                "PLACED_FEATURE",
            ),
        ];
        for (registry, module, key) in rows {
            let files = generated(&[], &[(registry, &["minecraft:x"])]).unwrap();
            assert!(
                files.contains_key(&format!("src/{module}_keys.rs")),
                "{registry}"
            );
            let names = &files["src/registry_keys.rs"];
            assert!(
                names.contains(&format!("pub const {key}: RegistryKey<")),
                "{names}"
            );
        }

        assert_refused(
            generated(
                &[],
                &[
                    ("minecraft:carver", &["minecraft:x"]),
                    ("minecraft:worldgen/carver", &["minecraft:x"]),
                ],
            ),
            &["minecraft:carver", "minecraft:worldgen/carver"],
        );
        assert_refused(
            generated(&[], &[("other:thing", &["minecraft:x"])]),
            &["other:thing"],
        );
    }
}
