use mcrs_minecraft_protocol::wire::ensure;
use mcrs_minecraft_protocol::{Decode, Encode, Result, VarInt};
use mcrs_minecraft_team::{CollisionRule, NameTagVisibility, TeamOptions};
use mcrs_minecraft_text::{NamedColor, RawText};
use std::borrow::Cow;
use std::io::Write;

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
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            Self::Create { settings, members } => {
                0i8.encode(&mut w)?;
                settings.encode(&mut w)?;
                members.encode(w)
            }
            Self::Remove => 1i8.encode(w),
            Self::Update(settings) => {
                2i8.encode(&mut w)?;
                settings.encode(w)
            }
            Self::AddMembers(members) => {
                3i8.encode(&mut w)?;
                members.encode(w)
            }
            Self::RemoveMembers(members) => {
                4i8.encode(&mut w)?;
                members.encode(w)
            }
            Self::Unknown(id) => {
                ensure!(!(0..=4).contains(id), "team action {id} is a known action");
                id.encode(w)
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

#[derive(Clone, Debug, PartialEq)]
pub struct TeamSettings<'a> {
    pub display_name: RawText<'a>,
    pub prefix: RawText<'a>,
    pub suffix: RawText<'a>,
    pub name_tag_visibility: NameTagVisibility,
    pub collision_rule: CollisionRule,
    pub color: Option<NamedColor>,
    pub options: TeamOptions,
}

impl Encode for TeamSettings<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.display_name.encode(&mut w)?;
        self.prefix.encode(&mut w)?;
        self.suffix.encode(&mut w)?;
        self.name_tag_visibility.encode(&mut w)?;
        self.collision_rule.encode(&mut w)?;
        self.color
            .map(|color| VarInt(color as i32))
            .encode(&mut w)?;
        self.options.encode(w)
    }
}

impl<'a> Decode<'a> for TeamSettings<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Self {
            display_name: RawText::decode(r)?,
            prefix: RawText::decode(r)?,
            suffix: RawText::decode(r)?,
            name_tag_visibility: NameTagVisibility::decode(r)?,
            collision_rule: CollisionRule::decode(r)?,
            color: Option::<VarInt>::decode(r)?.map(color_of_id),
            options: TeamOptions::decode(r)?,
        })
    }
}

fn color_of_id(VarInt(id): VarInt) -> NamedColor {
    u32::try_from(id)
        .ok()
        .and_then(|id| char::from_digit(id, 16))
        .and_then(NamedColor::from_hex_digit)
        .unwrap_or(NamedColor::Black)
}
