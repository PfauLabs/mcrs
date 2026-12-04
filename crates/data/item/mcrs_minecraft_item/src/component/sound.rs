use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_sound::Sound;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_wire::{Decode, Encode};

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(transparent)]
pub struct BreakSound<M: Refs = Resolved>(pub Sound<M>);
