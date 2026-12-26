use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_sound::Sound;
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossbowChargingSounds<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Sound<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid: Option<Sound<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Sound<M>>,
}
