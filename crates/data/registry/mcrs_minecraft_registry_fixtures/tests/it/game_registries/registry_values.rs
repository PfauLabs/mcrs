use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_nbt::{NbtTag, TagRef};
use mcrs_minecraft_registries::ClientPacks;
use mcrs_minecraft_registry_fixtures::{sent_by, test_registries};
use mcrs_minecraft_snbt::parse_tag;

const UNTYPED_COPIES: [&str; 6] = [
    "minecraft:banner_pattern",
    "minecraft:instrument",
    "minecraft:jukebox_song",
    "minecraft:painting_variant",
    "minecraft:trim_material",
    "minecraft:trim_pattern",
];

fn crate_path(relative: &str) -> PathBuf {
    std::path::Path::new(".").join(relative)
}

fn read(relative: &str) -> String {
    let path = crate_path(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

struct Golden {
    registries: BTreeMap<String, BTreeMap<String, NbtTag>>,
}

fn golden() -> Golden {
    let mut registries: BTreeMap<String, BTreeMap<String, NbtTag>> = BTreeMap::new();
    for line in fixture("registry_values").text().lines() {
        let mut fields = line.splitn(3, ' ');
        let registry = fields.next().unwrap();
        let entries = registries.entry(registry.to_string()).or_default();
        match (fields.next(), fields.next()) {
            (None, None) => {}
            (Some(entry), Some(snbt)) => {
                let tag = parse_tag(snbt)
                    .unwrap_or_else(|e| panic!("{registry} {entry}: snbt does not parse: {e:?}"));
                assert!(
                    entries.insert(entry.to_string(), tag).is_none(),
                    "{registry} {entry} appears twice in the golden"
                );
            }
            _ => panic!("malformed golden line: {line}"),
        }
    }
    Golden { registries }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Difference {
    path: String,
    ours: &'static str,
    game: &'static str,
}

fn kind(tag: Option<TagRef<'_>>) -> &'static str {
    match tag {
        None => "absent",
        Some(TagRef::End) => "end",
        Some(TagRef::Byte(_)) => "byte",
        Some(TagRef::Short(_)) => "short",
        Some(TagRef::Int(_)) => "int",
        Some(TagRef::Long(_)) => "long",
        Some(TagRef::Float(_)) => "float",
        Some(TagRef::Double(_)) => "double",
        Some(TagRef::ByteArray(_)) => "byte_array",
        Some(TagRef::String(_)) => "string",
        Some(TagRef::List(_)) => "list",
        Some(TagRef::Compound(_)) => "compound",
        Some(TagRef::IntArray(_)) => "int_array",
        Some(TagRef::LongArray(_)) => "long_array",
    }
}

fn same_leaf(ours: TagRef<'_>, game: TagRef<'_>) -> bool {
    match (ours, game) {
        (TagRef::End, TagRef::End) => true,
        (TagRef::Byte(a), TagRef::Byte(b)) => a == b,
        (TagRef::Short(a), TagRef::Short(b)) => a == b,
        (TagRef::Int(a), TagRef::Int(b)) => a == b,
        (TagRef::Long(a), TagRef::Long(b)) => a == b,
        (TagRef::Float(a), TagRef::Float(b)) => a.to_bits() == b.to_bits(),
        (TagRef::Double(a), TagRef::Double(b)) => a.to_bits() == b.to_bits(),
        (TagRef::ByteArray(a), TagRef::ByteArray(b)) => a == b,
        (TagRef::String(a), TagRef::String(b)) => a == b,
        (TagRef::IntArray(a), TagRef::IntArray(b)) => a == b,
        (TagRef::LongArray(a), TagRef::LongArray(b)) => a == b,
        _ => false,
    }
}

fn visit(
    path: String,
    ours: Option<TagRef<'_>>,
    game: Option<TagRef<'_>>,
    out: &mut Vec<Difference>,
) {
    match (ours, game) {
        (Some(TagRef::Compound(a)), Some(TagRef::Compound(b))) => {
            let keys: BTreeSet<Cow<'_, str>> = a
                .iter()
                .chain(b.iter())
                .map(|(key, _)| key.as_str())
                .collect();
            for key in keys {
                visit(format!("{path}.{key}"), a.get(&key), b.get(&key), out);
            }
        }
        (Some(TagRef::List(a)), Some(TagRef::List(b))) => {
            for index in 0..a.len().max(b.len()) {
                visit(format!("{path}[{index}]"), a.get(index), b.get(index), out);
            }
        }
        (a, b) => {
            let differs = match (a, b) {
                (Some(a), Some(b)) => kind(Some(a)) != kind(Some(b)) || !same_leaf(a, b),
                _ => true,
            };
            if differs {
                out.push(Difference {
                    path,
                    ours: kind(a),
                    game: kind(b),
                });
            }
        }
    }
}

fn walk(ours: TagRef<'_>, game: TagRef<'_>) -> Vec<Difference> {
    let mut out = Vec::new();
    visit("$".to_string(), Some(ours), Some(game), &mut out);
    out.sort();
    out
}

const SECTION_UNTYPED_COPIES: &str = "[registries whose untyped copies are replaced]";
const SECTION_OTHERS: &str = "[other compared registries]";

fn vanilla_entries(registry: &str) -> Option<BTreeMap<String, NbtTag>> {
    let sent = |packs| {
        sent_by(test_registries(), packs)
            .registries
            .into_iter()
            .find(|(sent, _)| sent.as_str() == registry)
            .map(|(_, entries)| entries)
    };
    let (full, known) = (sent(ClientPacks::Unknown)?, sent(ClientPacks::Known)?);
    Some(
        full.into_iter()
            .zip(known)
            .filter(|(_, (_, known))| known.is_none())
            .filter_map(|((name, data), _)| Some((name.to_string(), data?)))
            .collect(),
    )
}

fn render(registry: &str, entry: &str, difference: &Difference) -> String {
    let Difference { path, ours, game } = difference;
    if ours == game {
        format!("{registry} {path} ours={ours} game={game} differs in {entry}")
    } else {
        format!("{registry} {path} ours={ours} game={game}")
    }
}

fn compare_registry(
    registry: &str,
    ours: &BTreeMap<String, NbtTag>,
    game: &BTreeMap<String, NbtTag>,
) -> BTreeSet<String> {
    let entries: BTreeSet<&String> = ours.keys().chain(game.keys()).collect();
    let mut lines = BTreeSet::new();
    for entry in entries {
        match (ours.get(entry), game.get(entry)) {
            (Some(ours), Some(game)) => {
                for difference in walk(ours.view(), game.view()) {
                    lines.insert(render(registry, entry, &difference));
                }
            }
            (ours, game) => {
                lines.insert(format!(
                    "{registry} entry {entry} ours={} game={}",
                    kind(ours.map(NbtTag::view)),
                    kind(game.map(NbtTag::view))
                ));
            }
        }
    }
    lines
}

fn sections(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = None;
    for line in text.lines().filter(|line| !line.is_empty()) {
        if line.starts_with('[') {
            current = Some(line.to_string());
            sections.entry(line.to_string()).or_default();
        } else {
            sections
                .get_mut(
                    current
                        .as_deref()
                        .expect("a line before any section header"),
                )
                .unwrap()
                .push(line.to_string());
        }
    }
    sections
}

#[test]
fn the_synced_values_differ_from_the_game_as_recorded() {
    let golden = golden();

    let mut untyped_copies = BTreeSet::new();
    let mut others = BTreeSet::new();
    for (registry, game) in &golden.registries {
        let Some(ours) = vanilla_entries(registry) else {
            continue;
        };
        let lines = compare_registry(registry, &ours, game);
        if UNTYPED_COPIES.contains(&registry.as_str()) {
            if lines.is_empty() {
                untyped_copies.insert(format!("{registry} no differences"));
            }
            untyped_copies.extend(lines);
        } else {
            others.extend(lines);
        }
    }

    let computed = BTreeMap::from([
        (
            SECTION_UNTYPED_COPIES.to_string(),
            untyped_copies.into_iter().collect::<Vec<_>>(),
        ),
        (
            SECTION_OTHERS.to_string(),
            others.into_iter().collect::<Vec<_>>(),
        ),
    ]);
    for (section, lines) in &computed {
        println!("difference: {section}");
        for line in lines {
            println!("difference: {line}");
        }
    }
    assert_eq!(
        sections(&read("tests/fixtures/registry_value_differences.txt")),
        computed,
        "the recorded differences and the computed ones disagree"
    );
}
