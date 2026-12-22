use bevy_ecs::component::{Component, ComponentId, Immutable};
use bevy_ecs::world::{FilteredEntityRef, World};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::entry_changes::queue_changes;

pub trait EntryValue: Component<Mutability = Immutable> + Default {
    fn entry(&self) -> MetaDataValue<'static>;
}

pub trait SpawnData: Component<Mutability = Immutable> + Default {
    fn spawn_data(&self) -> i32;
}

pub trait BitsValue: Component<Mutability = Immutable> + Default {
    fn bits(&self) -> u8;
}

pub trait BitsValues {
    fn register(world: &mut World) -> Vec<ComponentId>;

    fn read(entity: &FilteredEntityRef<'_, '_>) -> Option<u8>;

    fn default_bits() -> u8;
}

macro_rules! bits_values {
    ($($value:ident),+) => {
        impl<$($value: BitsValue),+> BitsValues for ($($value,)+) {
            fn register(world: &mut World) -> Vec<ComponentId> {
                vec![$(queue_changes::<$value>(world)),+]
            }

            fn read(entity: &FilteredEntityRef<'_, '_>) -> Option<u8> {
                let present = false $(|| entity.contains::<$value>())+;
                let bits = 0 $(| entity
                    .get::<$value>()
                    .map_or_else(|| $value::default().bits(), $value::bits))+;
                present.then_some(bits)
            }

            fn default_bits() -> u8 {
                0 $(| $value::default().bits())+
            }
        }
    };
}

bits_values!(A);
bits_values!(A, B);
bits_values!(A, B, C);
bits_values!(A, B, C, D);
bits_values!(A, B, C, D, E);
bits_values!(A, B, C, D, E, F);
bits_values!(A, B, C, D, E, F, G);
bits_values!(A, B, C, D, E, F, G, H);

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
            fn entry(&self) -> mcrs_minecraft_protocol_field::entity::MetaDataValue<'static> {
                $wire(self.0)
            }
        }
    };
}

macro_rules! flag_value {
    ($name:ident = $bit:expr) => {
        #[derive(bevy_ecs::component::Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
        #[component(immutable)]
        pub struct $name(pub bool);

        impl $crate::BitsValue for $name {
            fn bits(&self) -> u8 {
                if self.0 { $bit } else { 0 }
            }
        }
    };
}

pub(crate) use {entry_value, flag_value};

pub(crate) const fn var_int(value: i32) -> MetaDataValue<'static> {
    MetaDataValue::VarInt(VarInt(value))
}

pub(crate) const fn byte(value: u8) -> MetaDataValue<'static> {
    MetaDataValue::Byte(value.cast_signed())
}
