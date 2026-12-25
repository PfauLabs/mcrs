use std::fmt;

use mcrs_minecraft_codec::ObjectOnly;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_data_value::{DataKind, DataValue, data_value};
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::{self, IgnoredAny, Visitor};
use serde::{Deserialize, Deserializer};

use crate::filter::FilterSection;
use crate::json::read_json;
use crate::lenient::Lenient;
use crate::{PackDiagnostic, PackType};

const MIN_STATED_PACK_FORMAT: u32 = 15;

fn last_legacy(pack_type: PackType) -> u32 {
    match pack_type {
        PackType::Data => 81,
        PackType::Resource => 64,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Format(u32, u32);

fn current(pack_type: PackType) -> Format {
    let version = &VERSION.pack_version;
    match pack_type {
        PackType::Data => Format(version.data_major, version.data_minor),
        PackType::Resource => Format(version.resource_major, version.resource_minor),
    }
}

pub(crate) struct Metadata {
    pub(crate) features: Vec<ResourceLocationBuf>,
    pub(crate) filter: Option<Lenient<ObjectOnly<FilterSection>>>,
    pub(crate) overlays: Vec<String>,
}

#[derive(Deserialize)]
struct Root {
    pack: ObjectOnly<PackSection>,
    features: Option<ObjectOnly<FeaturesSection>>,
    filter: Option<Lenient<ObjectOnly<FilterSection>>>,
    overlays: Option<ObjectOnly<OverlaysSection>>,
}

#[derive(Deserialize)]
struct PackSection {
    #[serde(rename = "description")]
    _description: Description,
    min_format: Option<Lenient<Bound>>,
    max_format: Option<Lenient<Bound>>,
    pack_format: Option<Lenient<u32>>,
    supported_formats: Option<Lenient<Legacy>>,
}

#[derive(Deserialize)]
struct FeaturesSection {
    enabled: Vec<ResourceLocationBuf>,
}

#[derive(Deserialize)]
struct OverlaysSection {
    entries: Vec<ObjectOnly<OverlayEntry>>,
}

#[derive(Deserialize)]
struct OverlayEntry {
    directory: OverlayDirectory,
    min_format: Option<Lenient<Bound>>,
    max_format: Option<Lenient<Bound>>,
    formats: Option<Lenient<Legacy>>,
}

struct Description;

fn described<E: de::Error>(parts: usize) -> Result<Description, E> {
    if parts == 0 {
        return Err(E::custom("the description is empty"));
    }
    Ok(Description)
}

impl<'de> Deserialize<'de> for Description {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DescriptionVisitor;

        impl<'de> Visitor<'de> for DescriptionVisitor {
            type Value = Description;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a text component")
            }

            fn visit_str<E>(self, _: &str) -> Result<Description, E> {
                Ok(Description)
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Description, A::Error> {
                let mut parts = 0_usize;
                while seq.next_element::<IgnoredAny>()?.is_some() {
                    parts = parts.saturating_add(1);
                }
                described(parts)
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Description, A::Error> {
                let mut fields = 0_usize;
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {
                    fields = fields.saturating_add(1);
                }
                described(fields)
            }
        }

        deserializer.deserialize_any(DescriptionVisitor)
    }
}

struct OverlayDirectory(String);

impl<'de> Deserialize<'de> for OverlayDirectory {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        let valid = !matches!(name.as_str(), "" | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        if valid {
            Ok(Self(name))
        } else {
            Err(de::Error::custom(format!(
                "overlay directory {name:?} is not a name over [-_a-zA-Z0-9.]"
            )))
        }
    }
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum Bound {
    Major(u32),
    List(Vec<u32>),
}

impl Bound {
    fn parts(&self) -> Result<(u32, Option<u32>), String> {
        match self {
            Bound::Major(major) => Ok((*major, None)),
            Bound::List(list) => match list[..] {
                [major] => Ok((major, None)),
                [major, minor, ..] => Ok((major, Some(minor))),
                _ => Err(format!(
                    "a format is [major] or [major, minor], not {list:?}"
                )),
            },
        }
    }

    fn lower(&self) -> Result<Format, String> {
        self.parts()
            .map(|(major, minor)| Format(major, minor.unwrap_or(0)))
    }

    fn upper(&self) -> Result<Format, String> {
        self.parts()
            .map(|(major, minor)| Format(major, minor.unwrap_or(u32::MAX)))
    }
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum Legacy {
    One(u32),
    Pair([u32; 2]),
    Range {
        min_inclusive: u32,
        max_inclusive: u32,
    },
}

impl Legacy {
    fn range(&self, name: &str) -> Result<(Format, Format), String> {
        let (low, high) = match *self {
            Legacy::One(major) => (major, major),
            Legacy::Pair([low, high]) => (low, high),
            Legacy::Range {
                min_inclusive,
                max_inclusive,
            } => (min_inclusive, max_inclusive),
        };
        if low <= high {
            Ok((Format(low, 0), Format(high, u32::MAX)))
        } else {
            Err(format!("the bounds of {name} are in reverse order"))
        }
    }
}

fn declared_range(
    min: &Option<Lenient<Bound>>,
    max: &Option<Lenient<Bound>>,
    legacy: Option<&Legacy>,
    legacy_name: &str,
    last_legacy: u32,
) -> Result<Option<(Format, Format)>, String> {
    let min = Lenient::get(min, "min_format")?;
    let max = Lenient::get(max, "max_format")?;
    let legacy = legacy.map(|legacy| legacy.range(legacy_name)).transpose()?;
    match (min, max) {
        (Some(min), Some(max)) => {
            let (low, high) = (min.lower()?, max.upper()?);
            if low > high {
                return Err("min_format is above max_format".to_owned());
            }
            if let Some((from, to)) = legacy {
                if from.0 != low.0 {
                    return Err(format!("{legacy_name} does not start at min_format"));
                }
                if to.0 != high.0 && to.0 != last_legacy {
                    return Err(format!(
                        "{legacy_name} ends at neither max_format nor format {last_legacy}"
                    ));
                }
            }
            Ok(Some((low, high)))
        }
        (None, None) => match legacy {
            Some((_, high)) if high.0 > last_legacy => Err(format!(
                "{legacy_name} alone cannot go above format {last_legacy}"
            )),
            range => Ok(range),
        },
        _ => Err("min_format and max_format must be given together".to_owned()),
    }
}

fn check_pack_formats(section: &PackSection, last_legacy: u32) -> Result<(), String> {
    let legacy = Lenient::get(&section.supported_formats, "supported_formats")?;
    let pack_format = Lenient::get(&section.pack_format, "pack_format")?.copied();
    let declared = declared_range(
        &section.min_format,
        &section.max_format,
        legacy,
        "supported_formats",
        last_legacy,
    )?;
    let Some((low, high)) = declared else {
        return match pack_format {
            None => Err("no format is declared".to_owned()),
            Some(pack_format) if pack_format > last_legacy => Err(format!(
                "pack_format above {last_legacy} needs min_format and max_format"
            )),
            Some(_) => Ok(()),
        };
    };
    if low.0 > last_legacy {
        if legacy.is_some() {
            return Err(format!(
                "supported_formats is not allowed above format {last_legacy}"
            ));
        }
    } else if legacy.is_none() || pack_format.is_none() {
        return Err(format!(
            "a range reaching format {last_legacy} needs supported_formats and pack_format"
        ));
    }
    match pack_format {
        Some(pack_format) if !(low.0..=high.0).contains(&pack_format) => {
            Err(format!("pack_format {pack_format} is outside the range"))
        }
        Some(pack_format) if pack_format < MIN_STATED_PACK_FORMAT => Err(format!(
            "pack_format {pack_format} is below {MIN_STATED_PACK_FORMAT}"
        )),
        _ => Ok(()),
    }
}

struct Overlays {
    applied: Vec<String>,
    skipped: Vec<String>,
}

fn overlays(
    entries: Vec<ObjectOnly<OverlayEntry>>,
    pack_type: PackType,
) -> Result<Overlays, String> {
    let last_legacy = last_legacy(pack_type);
    let mut declared = Vec::new();
    let mut skipped = Vec::new();
    for ObjectOnly(entry) in entries {
        let name = &entry.directory.0;
        let formats = Lenient::get(&entry.formats, "formats")
            .map_err(|reason| format!("overlay {name}: {reason}"))?;
        let range = declared_range(
            &entry.min_format,
            &entry.max_format,
            formats,
            "formats",
            last_legacy,
        )
        .map_err(|reason| format!("overlay {name}: {reason}"))?;
        match range {
            Some(range) => declared.push((entry, range)),
            None => skipped.push(entry.directory.0),
        }
    }

    let legacy = declared.iter().any(|(_, (low, _))| low.0 <= last_legacy);
    let current = current(pack_type);
    let mut applied = Vec::new();
    for (entry, (low, high)) in declared {
        let name = entry.directory.0;
        match (legacy, entry.formats.is_some()) {
            (true, false) => {
                return Err(format!(
                    "overlay {name}: formats is required when an overlay reaches format {last_legacy}"
                ));
            }
            (false, true) => {
                return Err(format!(
                    "overlay {name}: formats is not allowed above format {last_legacy}"
                ));
            }
            _ => {}
        }
        if (low..=high).contains(&current) {
            applied.push(name);
        }
    }
    Ok(Overlays { applied, skipped })
}

pub(crate) fn read(
    pack_type: PackType,
    pack: &str,
    bytes: &[u8],
    known_features: &[ResourceLocationBuf],
    diagnostics: &mut Vec<PackDiagnostic>,
) -> Result<Metadata, String> {
    let value: DataValue = read_json(bytes).map_err(|e| e.message)?;
    let is_null = |section: &str| {
        (value.as_ref().entries().into_iter().flatten())
            .any(|(key, value)| key == section && value.kind() == DataKind::Null)
    };
    if let Some(section) = ["features", "overlays"]
        .into_iter()
        .find(|key| is_null(key))
    {
        return Err(format!("the section `{section}` is null"));
    }
    let null_filter = is_null("filter").then_some(Lenient::Invalid(IgnoredAny));
    let ObjectOnly(root) = value
        .read::<ObjectOnly<Root>, de::value::Error>()
        .map_err(|e| e.to_string())?;

    let features = root.features.map(|f| f.0.enabled).unwrap_or_default();
    let unknown: Vec<&str> = features
        .iter()
        .filter(|feature| !known_features.contains(feature))
        .map(ResourceLocationBuf::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(format!("unknown features {}", unknown.join(", ")));
    }

    let entries = root.overlays.map(|o| o.0.entries).unwrap_or_default();
    let overlays = overlays(entries, pack_type)?;

    if let Err(reason) = check_pack_formats(&root.pack.0, last_legacy(pack_type)) {
        diagnostics.push(PackDiagnostic::UnknownCompatibility {
            pack: pack.to_owned(),
            reason,
        });
    }
    diagnostics.extend(overlays.skipped.into_iter().map(|directory| {
        PackDiagnostic::OverlaySkipped {
            pack: pack.to_owned(),
            directory,
            reason: "no format is declared".to_owned(),
        }
    }));

    Ok(Metadata {
        features,
        filter: null_filter.or(root.filter),
        overlays: overlays.applied,
    })
}
