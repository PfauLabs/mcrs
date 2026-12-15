use alloc::collections::BTreeMap;
use alloc::string::String;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NoMemory {}

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Brain {
    #[cfg_attr(feature = "serde", serde(default))]
    pub memories: BTreeMap<String, NoMemory>,
}
