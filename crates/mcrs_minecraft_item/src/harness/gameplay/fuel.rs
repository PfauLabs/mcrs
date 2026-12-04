use crate::component::{BrewingFuel, Compostable, CookingFuel, ResolvableFloat, ResolvableInt};
use crate::harness::Sample;
use mcrs_minecraft_nbt::{COMPOUND_ID, FLOAT_ID, INT_ID, STRING_ID};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};

macro_rules! fuel_samples {
    ($($ty:ident { $($field:ident: $field_ty:ident = $constant:expr),+ }),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", COMPOUND_ID), $((stringify!($field), self.$field.nbt_tag()),)+]
            }

            fn samples() -> Vec<Self> {
                vec![
                    $ty { $($field: $field_ty::Constant($constant),)+ },
                    $ty { $($field: $field_ty::reference(ResourceLocationBuf::minecraft(stringify!($field)).unwrap()),)+ },
                ]
            }
        }
    )*};
}

fuel_samples! {
    Compostable { layers: ResolvableInt = 3 },
    CookingFuel { burn_time: ResolvableInt = 3, speed_multiplier: ResolvableFloat = 3.0 },
    BrewingFuel { uses: ResolvableInt = 3, speed_multiplier: ResolvableFloat = 3.0 },
}

impl ResolvableInt {
    pub fn reference(location: ResourceLocationBuf) -> Self {
        ResolvableInt::Reference(ResourceKeyBuf::from_location(location))
    }

    pub(super) fn nbt_tag(&self) -> u8 {
        match self {
            ResolvableInt::Constant(_) => INT_ID,
            ResolvableInt::Reference(_) => STRING_ID,
        }
    }
}

impl ResolvableFloat {
    pub fn reference(location: ResourceLocationBuf) -> Self {
        ResolvableFloat::Reference(ResourceKeyBuf::from_location(location))
    }

    pub(super) fn nbt_tag(&self) -> u8 {
        match self {
            ResolvableFloat::Constant(_) => FLOAT_ID,
            ResolvableFloat::Reference(_) => STRING_ID,
        }
    }
}
