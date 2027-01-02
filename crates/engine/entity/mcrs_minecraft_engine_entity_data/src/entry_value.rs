use bevy_ecs::component::{Component, Immutable};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_protocol::{Result, VarInt};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::RawText;

pub trait EntryValue: Component<Mutability = Immutable> + Default {
    fn entry(&self) -> EntryData;
}

pub trait EntryView {
    type Source: Component<Mutability = Immutable>;

    fn entry(source: &Self::Source) -> EntryData;

    fn default_entry() -> EntryData;
}

impl<C: EntryValue> EntryView for C {
    type Source = C;

    fn entry(source: &C) -> EntryData {
        EntryValue::entry(source)
    }

    fn default_entry() -> EntryData {
        C::default().entry()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EntryData {
    Value(MetaDataValue<'static>),
    Text(Text<Named>),
    OptionalText(Option<Text<Named>>),
}

impl EntryData {
    pub(crate) fn on_wire<L: NameIds + IdNames>(
        self,
        names: &L,
        scratch: &mut Vec<u8>,
    ) -> Result<MetaDataValue<'static>> {
        let mut raw =
            |text: &Text<Named>| write_text(text, names, scratch).map(RawText::into_owned);
        Ok(match self {
            Self::Value(value) => value,
            Self::Text(text) => MetaDataValue::Text(raw(&text)?),
            Self::OptionalText(text) => {
                MetaDataValue::OptionalText(text.as_ref().map(raw).transpose()?)
            }
        })
    }
}

pub trait BitsValue: Component<Mutability = Immutable> + Default {
    fn bits(&self) -> u8;
}

macro_rules! entry_value {
    ($name:ident($value:ty) = $default:expr => $wire:path) => {
        #[derive(bevy_ecs::component::Component, Clone, Copy, Debug, PartialEq)]
        #[component(immutable)]
        pub struct $name(pub $value);

        impl Default for $name {
            fn default() -> Self {
                Self($default)
            }
        }

        impl $crate::EntryValue for $name {
            fn entry(&self) -> $crate::EntryData {
                $crate::EntryData::Value($wire(self.0))
            }
        }
    };
}

macro_rules! flag_value {
    ($name:ident = $bit:expr) => {
        #[derive(bevy_ecs::component::Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
        #[component(immutable)]
        pub struct $name(pub bool);

        $crate::entry_value::flag_bits!($name = $bit);
    };
}

macro_rules! flag_bits {
    ($name:ident = $bit:expr) => {
        impl $crate::BitsValue for $name {
            fn bits(&self) -> u8 {
                if self.0 { $bit } else { 0 }
            }
        }
    };
}

pub(crate) use {entry_value, flag_bits, flag_value};

pub(crate) const fn var_int(value: i32) -> MetaDataValue<'static> {
    MetaDataValue::VarInt(VarInt(value))
}

pub(crate) const fn byte(value: u8) -> MetaDataValue<'static> {
    MetaDataValue::Byte(value.cast_signed())
}
