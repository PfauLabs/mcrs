use mcrs_minecraft_data_value::{DataKind, DataValue};
use serde::de;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeMarker {
    pub ticks: u32,
    pub show_in_commands: bool,
}

fn non_negative_ticks<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let ticks: i32 = mcrs_minecraft_codec::strict(d)?;
    u32::try_from(ticks).map_err(|_| de::Error::custom(format!("ticks {ticks} is negative")))
}

#[derive(Serialize, Deserialize)]
struct FullTimeMarker {
    #[serde(deserialize_with = "non_negative_ticks")]
    ticks: u32,
    #[serde(default)]
    show_in_commands: bool,
}

impl From<FullTimeMarker> for TimeMarker {
    fn from(full: FullTimeMarker) -> Self {
        TimeMarker {
            ticks: full.ticks,
            show_in_commands: full.show_in_commands,
        }
    }
}

impl<'de> Deserialize<'de> for TimeMarker {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(d)?;
        if value.as_ref().kind() == DataKind::Map {
            return value
                .read::<FullTimeMarker, D::Error>()
                .map(TimeMarker::from);
        }
        (value.as_ref().integer())
            .and_then(|ticks| i32::try_from(ticks).ok())
            .and_then(|ticks| u32::try_from(ticks).ok())
            .map(|ticks| TimeMarker {
                ticks,
                show_in_commands: false,
            })
            .ok_or_else(|| de::Error::custom("expected a tick count or an object with `ticks`"))
    }
}

impl Serialize for TimeMarker {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.show_in_commands {
            FullTimeMarker {
                ticks: self.ticks,
                show_in_commands: true,
            }
            .serialize(s)
        } else {
            s.serialize_u32(self.ticks)
        }
    }
}
