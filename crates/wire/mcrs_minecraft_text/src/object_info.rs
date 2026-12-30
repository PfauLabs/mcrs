use mcrs_minecraft_codec::is_true;
use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_profile::{Profile, ProfileIdentity};
use mcrs_minecraft_resource::{ResourceLocationBuf, rl};
use serde::{Serialize, de};

use crate::field_name;
use crate::held_fields::{read, required};

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(untagged)]
pub enum ObjectInfo {
    Atlas {
        #[serde(skip_serializing_if = "is_default_atlas")]
        atlas: ResourceLocationBuf,
        sprite: ResourceLocationBuf,
    },
    Player {
        player: Profile,
        #[serde(skip_serializing_if = "is_true")]
        hat: bool,
    },
}

impl ObjectInfo {
    pub(crate) fn from_held<E: de::Error>(fields: DataValueRef<'_>) -> Result<Self, E> {
        let atlas = || {
            Ok(Self::Atlas {
                atlas: read(fields, field_name::ATLAS)?.unwrap_or_else(default_atlas),
                sprite: required(fields, field_name::SPRITE)?,
            })
        };
        let player = || {
            Ok(Self::Player {
                player: required(fields, field_name::PLAYER)?,
                hat: read(fields, field_name::HAT)?.unwrap_or(true),
            })
        };
        match read::<String, E>(fields, field_name::OBJECT)?.as_deref() {
            None => atlas().or_else(|_: E| player()),
            Some(field_name::ATLAS) => atlas(),
            Some(field_name::PLAYER) => player(),
            Some(other) => Err(E::custom(format_args!("Unknown element id: {other}"))),
        }
    }

    pub fn write_default_text(&self, out: &mut String) {
        match self {
            Self::Atlas { atlas, sprite, .. } => {
                out.push('[');
                out.push_str(short_name(sprite));
                if atlas.as_str() != "minecraft:blocks" {
                    out.push('@');
                    out.push_str(short_name(atlas));
                }
                out.push(']');
            }
            Self::Player { player, .. } => {
                let name = match &player.profile {
                    ProfileIdentity::Full(full) => Some(&full.name),
                    ProfileIdentity::Partial { name, .. } => name.as_ref(),
                };
                match name {
                    Some(name) => {
                        out.push('[');
                        out.push_str(&name.0);
                        out.push_str(" head]");
                    }
                    None => out.push_str("[unknown player head]"),
                }
            }
        }
    }
}

fn short_name(location: &ResourceLocationBuf) -> &str {
    if location.namespace() == "minecraft" {
        location.path()
    } else {
        location.as_str()
    }
}

fn default_atlas() -> ResourceLocationBuf {
    rl!("minecraft:blocks").to_buf()
}

fn is_default_atlas(atlas: &ResourceLocationBuf) -> bool {
    *atlas == default_atlas()
}
