use bevy_ecs::component::Component;
use mcrs_minecraft_codec::ArgbInt;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_registries::Named;

use crate::entry_value::{
    BitsValue, EntryData, EntryValue, byte, entry_value, flag_value, var_int,
};

#[derive(Component, Clone, Debug, Default, PartialEq)]
#[component(immutable)]
pub struct DisplayText(pub Text<Named>);

impl EntryValue for DisplayText {
    fn entry(&self) -> EntryData {
        EntryData::Text(self.0.clone())
    }
}

entry_value!(LineWidth(i32) = 200 => var_int);
entry_value!(TextBackground(ArgbInt) = ArgbInt(0x4000_0000) => argb);
entry_value!(TextOpacity(u8) = u8::MAX => byte);

const fn argb(color: ArgbInt) -> MetaDataValue<'static> {
    var_int(color.0)
}

flag_value!(TextShadow = 1 << 0);
flag_value!(SeeThrough = 1 << 1);
flag_value!(DefaultBackground = 1 << 2);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub enum TextAlignment {
    #[default]
    Center,
    Left,
    Right,
}

impl BitsValue for TextAlignment {
    fn bits(&self) -> u8 {
        match self {
            Self::Center => 0,
            Self::Left => 1 << 3,
            Self::Right => 1 << 4,
        }
    }
}
