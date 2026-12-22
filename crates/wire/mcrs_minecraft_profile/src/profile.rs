use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_wire::{Bounded, Decode, Encode, ErrorKind};
use std::fmt;
use std::io::Write;
use uuid::Uuid;

use serde::de::{Error as _, MapAccess, Visitor, value};
use serde::ser::{Error as _, SerializeMap};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use mcrs_minecraft_codec::IntArray;

use crate::player_name::{check_player_name, player_name};
use crate::property::{check_property, grouped_by_name, is_grouped_by_name, properties};
use crate::{
    GameProfileValue, MAX_PROPERTIES, PlayerModelType, PlayerName, ProfileError, ProfileIdentity,
    Property, ints_uuid, uuid_ints,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct SkinPatch {
    pub texture: Option<ResourceLocationBuf>,
    pub cape: Option<ResourceLocationBuf>,
    pub elytra: Option<ResourceLocationBuf>,
    pub model: Option<PlayerModelType>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Profile {
    pub profile: ProfileIdentity,
    pub skin: SkinPatch,
}

impl Profile {
    pub fn named(name: &str) -> Result<Self, ProfileError<'_>> {
        Ok(Profile {
            profile: ProfileIdentity::Partial {
                name: Some(player_name(name)?),
                id: None,
                properties: Vec::new(),
            },
            skin: SkinPatch::default(),
        })
    }

    pub fn check(&self) -> Result<(), ProfileError<'_>> {
        let (name, properties) = match &self.profile {
            ProfileIdentity::Full(profile) => (Some(&profile.name), &profile.properties),
            ProfileIdentity::Partial {
                name, properties, ..
            } => (name.as_ref(), properties),
        };
        if let Some(name) = name {
            check_player_name(&name.0)?;
        }
        for property in properties {
            check_property(property)?;
        }
        if properties.len() > MAX_PROPERTIES {
            return Err(ProfileError::TooManyProperties(properties.len()));
        }
        if !is_grouped_by_name(properties) {
            return Err(ProfileError::UngroupedProperties);
        }
        Ok(())
    }
}

impl Serialize for Profile {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.check().map_err(S::Error::custom)?;
        let mut map = s.serialize_map(None)?;
        let properties = match &self.profile {
            ProfileIdentity::Full(profile) => {
                map.serialize_entry("id", &uuid_ints(profile.id))?;
                map.serialize_entry("name", &profile.name)?;
                &profile.properties
            }
            ProfileIdentity::Partial {
                name,
                id,
                properties,
            } => {
                if let Some(name) = name {
                    map.serialize_entry("name", name)?;
                }
                if let Some(id) = id {
                    map.serialize_entry("id", &uuid_ints(*id))?;
                }
                properties
            }
        };
        if !properties.is_empty() {
            map.serialize_entry("properties", properties)?;
        }
        for (key, texture) in [
            ("texture", &self.skin.texture),
            ("cape", &self.skin.cape),
            ("elytra", &self.skin.elytra),
        ] {
            if let Some(texture) = texture {
                map.serialize_entry(key, texture)?;
            }
        }
        if let Some(model) = &self.skin.model {
            map.serialize_entry("model", model)?;
        }
        map.end()
    }
}

#[derive(Deserialize)]
struct ProfileRepr {
    #[serde(default)]
    id: Option<IntArray<4>>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "properties")]
    properties: Vec<Property>,
    #[serde(default)]
    texture: Option<ResourceLocationBuf>,
    #[serde(default)]
    cape: Option<ResourceLocationBuf>,
    #[serde(default)]
    elytra: Option<ResourceLocationBuf>,
    #[serde(default)]
    model: Option<PlayerModelType>,
}

impl TryFrom<ProfileRepr> for Profile {
    type Error = String;

    fn try_from(repr: ProfileRepr) -> Result<Self, String> {
        let name = repr
            .name
            .as_deref()
            .map(player_name)
            .transpose()
            .map_err(|error| error.to_string())?;
        let id = repr.id.map(ints_uuid);
        let profile = match (id, name) {
            (Some(id), Some(name)) => ProfileIdentity::Full(GameProfileValue {
                id,
                name,
                properties: repr.properties,
            }),
            (id, name) => ProfileIdentity::Partial {
                name,
                id,
                properties: repr.properties,
            },
        };
        Ok(Profile {
            profile,
            skin: SkinPatch {
                texture: repr.texture,
                cape: repr.cape,
                elytra: repr.elytra,
                model: repr.model,
            },
        })
    }
}

impl<'de> Deserialize<'de> for Profile {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ProfileVisitor;

        impl<'de> Visitor<'de> for ProfileVisitor {
            type Value = Profile;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a profile or a player name")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Profile, E> {
                Profile::named(text).map_err(E::custom)
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Profile, A::Error> {
                ProfileRepr::deserialize(value::MapAccessDeserializer::new(map))?
                    .try_into()
                    .map_err(A::Error::custom)
            }
        }

        d.deserialize_any(ProfileVisitor)
    }
}

struct WireProperty<'a> {
    name: Bounded<&'a str, 64>,
    value: Bounded<&'a str, 32767>,
    signature: Option<Bounded<&'a str, 1024>>,
}

impl Encode for WireProperty<'_> {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        self.name.encode(&mut w)?;
        self.value.encode(&mut w)?;
        self.signature.encode(w)
    }
}

impl<'a> Decode<'a> for WireProperty<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(WireProperty {
            name: Bounded::decode(r)?,
            value: Bounded::decode(r)?,
            signature: Option::decode(r)?,
        })
    }
}

fn encode_properties(properties: &[Property], w: impl Write) -> mcrs_minecraft_wire::Result<()> {
    if properties.len() > MAX_PROPERTIES {
        let len = properties.len();
        return Err(ErrorKind::TooLong {
            len,
            max: MAX_PROPERTIES,
        }
        .into());
    }
    if !is_grouped_by_name(properties) {
        return Err(ErrorKind::Invalid("properties are not grouped by name".into()).into());
    }
    let wire: Vec<WireProperty> = properties
        .iter()
        .map(|p| WireProperty {
            name: Bounded(&p.name),
            value: Bounded(&p.value),
            signature: p.signature.as_deref().map(Bounded),
        })
        .collect();
    wire.encode(w)
}

fn decode_properties(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Vec<Property>> {
    let wire = Bounded::<Vec<WireProperty>, MAX_PROPERTIES>::decode(r)?.0;
    Ok(grouped_by_name(
        wire.into_iter()
            .map(|p| Property {
                name: p.name.0.into(),
                value: p.value.0.into(),
                signature: p.signature.map(|s| s.0.into()),
            })
            .collect(),
    ))
}

impl Encode for Profile {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        match &self.profile {
            ProfileIdentity::Full(profile) => {
                true.encode(&mut w)?;
                profile.id.encode(&mut w)?;
                profile.name.encode(&mut w)?;
                encode_properties(&profile.properties, &mut w)?;
            }
            ProfileIdentity::Partial {
                name,
                id,
                properties,
            } => {
                false.encode(&mut w)?;
                name.encode(&mut w)?;
                id.encode(&mut w)?;
                encode_properties(properties, &mut w)?;
            }
        }
        self.skin.texture.encode(&mut w)?;
        self.skin.cape.encode(&mut w)?;
        self.skin.elytra.encode(&mut w)?;
        self.skin
            .model
            .map(|model| model == PlayerModelType::Slim)
            .encode(w)
    }
}

impl Decode<'_> for Profile {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let profile = if bool::decode(r)? {
            ProfileIdentity::Full(GameProfileValue {
                id: Uuid::decode(r)?,
                name: PlayerName::decode(r)?,
                properties: decode_properties(r)?,
            })
        } else {
            ProfileIdentity::Partial {
                name: Option::decode(r)?,
                id: Option::decode(r)?,
                properties: decode_properties(r)?,
            }
        };
        Ok(Profile {
            profile,
            skin: SkinPatch {
                texture: Option::decode(r)?,
                cape: Option::decode(r)?,
                elytra: Option::decode(r)?,
                model: Option::<bool>::decode(r)?.map(|slim| {
                    if slim {
                        PlayerModelType::Slim
                    } else {
                        PlayerModelType::Wide
                    }
                }),
            },
        })
    }
}
