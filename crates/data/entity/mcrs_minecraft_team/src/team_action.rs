use mcrs_minecraft_wire::{Decode, Encode, Error, Result, Sink};
use std::borrow::Cow;
use std::vec::Vec;

use crate::team_settings::TeamSettings;

#[derive(Clone, Debug, PartialEq)]
pub enum TeamAction<'a> {
    Create {
        settings: TeamSettings<'a>,
        members: Vec<Cow<'a, str>>,
    },
    Remove,
    Update(TeamSettings<'a>),
    AddMembers(Vec<Cow<'a, str>>),
    RemoveMembers(Vec<Cow<'a, str>>),
    Unknown(i8),
}

impl Encode for TeamAction<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            Self::Create { settings, members } => {
                0i8.encode(out)?;
                settings.encode(out)?;
                members.encode(out)
            }
            Self::Remove => 1i8.encode(out),
            Self::Update(settings) => {
                2i8.encode(out)?;
                settings.encode(out)
            }
            Self::AddMembers(members) => {
                3i8.encode(out)?;
                members.encode(out)
            }
            Self::RemoveMembers(members) => {
                4i8.encode(out)?;
                members.encode(out)
            }
            Self::Unknown(id) => {
                if (0..=4).contains(id) {
                    return Err(Error::invalid("an unknown team action has a known id"));
                }
                id.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for TeamAction<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(match i8::decode(r)? {
            0 => Self::Create {
                settings: TeamSettings::decode(r)?,
                members: Vec::decode(r)?,
            },
            1 => Self::Remove,
            2 => Self::Update(TeamSettings::decode(r)?),
            3 => Self::AddMembers(Vec::decode(r)?),
            4 => Self::RemoveMembers(Vec::decode(r)?),
            id => Self::Unknown(id),
        })
    }
}
