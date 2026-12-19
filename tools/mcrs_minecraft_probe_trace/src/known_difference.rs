use std::fmt::Write;

use crate::{Scenario, StepTrace, Trace};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownDifference {
    #[serde(flatten)]
    pub step: StepTrace,
    pub reason: String,
}

pub fn differences(
    scenario: &Scenario,
    vanilla: &Trace,
    known: &[KnownDifference],
    mcrs: &Trace,
) -> anyhow::Result<String> {
    let mut text = String::new();
    for (index, difference) in known.iter().enumerate() {
        let id = &difference.step.id;
        if known
            .iter()
            .take(index)
            .any(|earlier| &earlier.step.id == id)
        {
            writeln!(text, "the step {id} has two known differences")?;
        }
        if !scenario.steps.iter().any(|step| &step.id == id) {
            writeln!(
                text,
                "the known difference {id} names no step of the scenario"
            )?;
        }
    }
    if vanilla.version != mcrs.version {
        writeln!(
            text,
            "version\n  vanilla: {:?}\n  mcrs: {:?}",
            vanilla.version, mcrs.version
        )?;
    }
    if vanilla.steps.len() != mcrs.steps.len() {
        writeln!(
            text,
            "step count\n  vanilla: {}\n  mcrs: {}",
            vanilla.steps.len(),
            mcrs.steps.len()
        )?;
    }
    for (reference, found) in vanilla.steps.iter().zip(&mcrs.steps) {
        let listed = known
            .iter()
            .find(|difference| difference.step.id == reference.id);
        let (origin, expected) = match listed {
            Some(difference) => ("known difference", &difference.step),
            None => ("vanilla", reference),
        };
        let expected_json = serde_json::to_value(expected)?;
        let found_json = serde_json::to_value(found)?;
        if expected_json != found_json {
            writeln!(
                text,
                "step {}\n  {origin}: {expected_json}\n  mcrs: {found_json}",
                reference.id
            )?;
        }
    }
    Ok(text)
}
