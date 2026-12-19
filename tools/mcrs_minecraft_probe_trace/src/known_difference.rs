use crate::{Action, StepTrace};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownDifferences {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<KnownDifference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<SkippedStep>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownDifference {
    #[serde(flatten)]
    pub step: StepTrace,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkippedStep {
    pub id: String,
    pub missing: String,
    pub reason: String,
}
