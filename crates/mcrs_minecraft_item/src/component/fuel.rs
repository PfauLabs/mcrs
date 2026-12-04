use serde::{Deserialize, Serialize};

use crate::component::common::{ResolvableFloat, ResolvableInt};

macro_rules! fuel {
    ($($ty:ident { $($field:ident: $field_ty:ident),+ }),* $(,)?) => {$(
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[derive(mcrs_minecraft_wire::Encode, mcrs_minecraft_wire::Decode)]
        #[serde(deny_unknown_fields)]
        pub struct $ty {
            $(pub $field: $field_ty,)+
        }
    )*};
}

fuel! {
    Compostable { layers: ResolvableInt },
    CookingFuel { burn_time: ResolvableInt, speed_multiplier: ResolvableFloat },
    BrewingFuel { uses: ResolvableInt, speed_multiplier: ResolvableFloat },
}
