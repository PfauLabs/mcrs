use mcrs_minecraft_text::{NamedColor, RawText};
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

use crate::collision_rule::CollisionRule;
use crate::name_tag_visibility::NameTagVisibility;
use crate::team_options::TeamOptions;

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
