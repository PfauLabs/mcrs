use mcrs_minecraft_banner_pattern::BannerPattern;
use mcrs_minecraft_registries::{Ref, Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use crate::component::enums::DyeColor;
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
#[serde(deny_unknown_fields)]
pub struct BannerLayer<M: Refs = Resolved> {
    pub pattern: Ref<M, mcrs_minecraft_banner_pattern::registry_keys::BannerPattern, BannerPattern>,
    pub color: DyeColor,
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Default,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(transparent)]
pub struct BannerPatterns<M: Refs = Resolved>(pub Vec<BannerLayer<M>>);
