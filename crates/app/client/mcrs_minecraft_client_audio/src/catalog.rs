use core::fmt;
use std::collections::{HashMap, HashSet};

use mcrs_minecraft_client_jar::LocalAssetIndex;
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};

const MAX_EVENT_DEPTH: usize = 16;
const SOUNDS_JSON_PATH: &str = "minecraft/sounds.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundEntryKind {
    #[default]
    File,
    Event,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundEntry {
    pub name: String,
    pub volume: f32,
    pub pitch: f32,
    pub weight: u32,
    pub stream: bool,
    pub attenuation_distance: Option<f32>,
    pub kind: SoundEntryKind,
}

#[derive(Deserialize)]
struct SoundEntryObject {
    name: String,
    #[serde(default = "default_unit")]
    volume: f32,
    #[serde(default = "default_unit")]
    pitch: f32,
    #[serde(default = "default_weight")]
    weight: u32,
    #[serde(default)]
    stream: bool,
    #[serde(default)]
    attenuation_distance: Option<f32>,
    #[serde(rename = "type", default)]
    kind: SoundEntryKind,
}

impl<'de> Deserialize<'de> for SoundEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EntryVisitor;

        impl<'de> Visitor<'de> for EntryVisitor {
            type Value = SoundEntry;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a sound path string or a sound entry object")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<SoundEntry, E> {
                Ok(SoundEntry {
                    name: value.to_owned(),
                    volume: 1.0,
                    pitch: 1.0,
                    weight: 1,
                    stream: false,
                    attenuation_distance: None,
                    kind: SoundEntryKind::File,
                })
            }

            fn visit_string<E: serde::de::Error>(self, value: String) -> Result<SoundEntry, E> {
                Ok(SoundEntry {
                    name: value,
                    volume: 1.0,
                    pitch: 1.0,
                    weight: 1,
                    stream: false,
                    attenuation_distance: None,
                    kind: SoundEntryKind::File,
                })
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<SoundEntry, A::Error> {
                let object = SoundEntryObject::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?;
                Ok(SoundEntry {
                    name: object.name,
                    volume: object.volume,
                    pitch: object.pitch,
                    weight: object.weight,
                    stream: object.stream,
                    attenuation_distance: object.attenuation_distance,
                    kind: object.kind,
                })
            }
        }

        deserializer.deserialize_any(EntryVisitor)
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SoundEventDef {
    #[serde(default)]
    pub sounds: Vec<SoundEntry>,
    #[serde(default)]
    pub subtitle: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedSound {
    pub asset_path: String,
    pub volume: f32,
    pub pitch: f32,
    pub attenuation_distance: Option<f32>,
    pub stream: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SoundCatalog {
    events: HashMap<String, SoundEventDef>,
}

impl SoundCatalog {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            events: HashMap::new(),
        }
    }

    #[must_use]
    pub fn parse(bytes: &[u8]) -> Self {
        match serde_json::from_slice::<HashMap<String, SoundEventDef>>(bytes) {
            Ok(events) => Self { events },
            Err(_) => Self::empty(),
        }
    }

    #[must_use]
    pub fn from_asset_index(index: Option<&LocalAssetIndex>) -> Self {
        let Some(index) = index else {
            return Self::empty();
        };
        let Some(bytes) = index.read_object(SOUNDS_JSON_PATH) else {
            return Self::empty();
        };
        Self::parse(&bytes)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    #[must_use]
    pub fn resolve(&self, event_name: &str, seed: i64) -> Option<ResolvedSound> {
        let mut visited = HashSet::new();
        self.resolve_inner(
            normalize_event_key(event_name),
            seed as u64,
            1.0,
            1.0,
            None,
            0,
            &mut visited,
        )
    }

    fn resolve_inner<'a>(
        &'a self,
        key: &'a str,
        state: u64,
        volume_acc: f32,
        pitch_acc: f32,
        attenuation_acc: Option<f32>,
        depth: usize,
        visited: &mut HashSet<&'a str>,
    ) -> Option<ResolvedSound> {
        if depth >= MAX_EVENT_DEPTH || !visited.insert(key) {
            return None;
        }
        let def = self.events.get(key)?;
        let next_state = mix_seed(state);
        let picked = pick_weighted(&def.sounds, next_state)?;
        let volume = volume_acc * sanitize_positive(picked.volume);
        let pitch = pitch_acc * sanitize_positive(picked.pitch);
        let attenuation_distance = picked.attenuation_distance.or(attenuation_acc);
        match picked.kind {
            SoundEntryKind::File => Some(ResolvedSound {
                asset_path: asset_object_path(&picked.name),
                volume,
                pitch,
                attenuation_distance,
                stream: picked.stream,
            }),
            SoundEntryKind::Event => self.resolve_inner(
                normalize_event_key(&picked.name),
                next_state,
                volume,
                pitch,
                attenuation_distance,
                depth + 1,
                visited,
            ),
        }
    }
}

fn default_unit() -> f32 {
    1.0
}

fn default_weight() -> u32 {
    1
}

fn sanitize_positive(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

fn normalize_event_key(event_name: &str) -> &str {
    event_name.strip_prefix("minecraft:").unwrap_or(event_name)
}

fn asset_object_path(name: &str) -> String {
    let (namespace, path) = match name.split_once(':') {
        Some((ns, rest)) if !ns.is_empty() => (ns, rest),
        _ => ("minecraft", name),
    };
    let clean_path = path.strip_suffix(".ogg").unwrap_or(path);
    format!("{namespace}/sounds/{clean_path}.ogg")
}

fn pick_weighted(entries: &[SoundEntry], state: u64) -> Option<&SoundEntry> {
    let total: u64 = entries
        .iter()
        .map(|entry| u64::from(entry.weight))
        .fold(0u64, u64::saturating_add);
    if total == 0 {
        return None;
    }
    let mut target = state % total;
    for entry in entries {
        let weight = u64::from(entry.weight);
        if weight == 0 {
            continue;
        }
        if target < weight {
            return Some(entry);
        }
        target -= weight;
    }
    None
}

fn mix_seed(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
