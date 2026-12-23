use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use crate::reader::Reader;
use crate::setting_error::SettingError;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WorldSettings {
    pub seed: u64,
    pub preset: String,
    pub local_packs: Vec<String>,
    pub spawn: Option<[f64; 3]>,
    pub join_distance: Option<u8>,
}

impl Default for WorldSettings {
    fn default() -> Self {
        Self {
            seed: 0,
            preset: "normal".to_owned(),
            local_packs: Vec::new(),
            spawn: None,
            join_distance: None,
        }
    }
}

impl WorldSettings {
    pub fn read(
        lookup: impl Fn(&str) -> Option<String>,
        mut report: impl FnMut(SettingError),
    ) -> Self {
        Self::read_from(&mut Reader {
            lookup: &lookup,
            report: &mut report,
        })
    }

    pub(crate) fn read_from<L: Fn(&str) -> Option<String>, R: FnMut(SettingError)>(
        reader: &mut Reader<'_, L, R>,
    ) -> Self {
        let defaults = Self::default();
        Self {
            seed: reader
                .read("WORLD_SEED", "a signed or an unsigned 64-bit number", seed)
                .unwrap_or(defaults.seed),
            preset: reader
                .read("WORLD_PRESET", "a preset name", |raw| {
                    (!raw.is_empty()).then(|| raw.to_lowercase())
                })
                .unwrap_or(defaults.preset),
            local_packs: reader
                .read(
                    "LOCAL_PACKS",
                    "pack folder names separated by commas",
                    |raw| {
                        raw.split(',')
                            .map(str::trim)
                            .filter(|name| !name.is_empty())
                            .map(|name| pack_folder(name).then(|| name.to_owned()))
                            .collect()
                    },
                )
                .unwrap_or(defaults.local_packs),
            spawn: reader.read("SPAWN", "x,y,z in blocks", |raw| {
                let mut at = raw.split(',').map(|part| {
                    part.trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|value| value.is_finite())
                });
                let spot = [at.next()??, at.next()??, at.next()??];
                at.next().is_none().then_some(spot)
            }),
            join_distance: reader.read("JOIN_DISTANCE", "columns from 0 to 32", |raw| {
                raw.parse().ok().filter(|columns| *columns <= 32)
            }),
        }
    }
}

fn pack_folder(name: &str) -> bool {
    !matches!(name, "." | "..") && !name.contains(['/', '\\'])
}

fn seed(raw: &str) -> Option<u64> {
    raw.parse::<i64>()
        .map(|seed| seed as u64)
        .or_else(|_| raw.parse::<u64>())
        .ok()
}
