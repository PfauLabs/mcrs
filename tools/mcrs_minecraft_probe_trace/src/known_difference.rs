use std::fmt::Write;

use crate::{Action, Scenario, StepTrace, Trace};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

impl KnownDifferences {
    fn skips(&self, id: &str) -> bool {
        self.skipped.iter().any(|skipped| skipped.id == id)
    }

    fn ids(&self) -> impl Iterator<Item = &str> {
        self.differences
            .iter()
            .map(|difference| difference.step.id.as_str())
            .chain(self.skipped.iter().map(|skipped| skipped.id.as_str()))
    }

    pub fn mcrs_scenario(&self, scenario: &Scenario) -> anyhow::Result<Scenario> {
        let mut mcrs = scenario.clone();
        mcrs.steps.retain(|step| !self.skips(&step.id));
        for step in &mut mcrs.steps {
            let replaced = self
                .differences
                .iter()
                .find(|difference| difference.step.id == step.id)
                .and_then(|difference| difference.action.clone());
            if let Some(action) = replaced {
                step.action = action;
            }
        }
        Ok(serde_json::from_value(serde_json::to_value(&mcrs)?)?)
    }
}

pub fn differences(
    scenario: &Scenario,
    vanilla: &Trace,
    known: &KnownDifferences,
    mcrs: &Trace,
) -> anyhow::Result<String> {
    let mut text = String::new();
    for (index, id) in known.ids().enumerate() {
        if known.ids().take(index).any(|earlier| earlier == id) {
            writeln!(text, "the step {id} has two known differences")?;
        }
        if !scenario.steps.iter().any(|step| step.id == id) {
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
    let compared = vanilla.steps.iter().filter(|step| !known.skips(&step.id));
    if compared.clone().count() != mcrs.steps.len() {
        writeln!(
            text,
            "step count\n  vanilla: {}\n  mcrs: {}",
            compared.clone().count(),
            mcrs.steps.len()
        )?;
    }
    for (reference, found) in compared.zip(&mcrs.steps) {
        let listed = known
            .differences
            .iter()
            .find(|difference| difference.step.id == reference.id);
        let (origin, expected) = match listed {
            Some(difference) => ("known difference", &difference.step),
            None => ("vanilla", reference),
        };
        let mut expected_json = serde_json::to_value(expected)?;
        let mut found_json = serde_json::to_value(found)?;
        drop_tree_numbering(&mut expected_json);
        drop_tree_numbering(&mut found_json);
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

fn drop_tree_numbering(step: &mut Value) {
    let Some(Value::Array(trees)) = step.get_mut("command_trees") else {
        return;
    };
    for tree in trees {
        if let Value::Object(tree) = tree {
            tree.remove("node_count");
            if let Some(Value::Array(roots)) = tree.get_mut("roots") {
                let mut paths = Vec::new();
                for root in roots.iter() {
                    node_paths(root, &mut Vec::new(), &mut paths);
                }
                roots
                    .iter_mut()
                    .for_each(|root| drop_node_index(root, &paths));
            }
        }
    }
}

fn node_paths(node: &Value, path: &mut Vec<Value>, paths: &mut Vec<(Value, Value)>) {
    let (Some(index), Some(name)) = (node.get("index"), node.get("name")) else {
        return;
    };
    path.push(name.clone());
    paths.push((index.clone(), Value::Array(path.clone())));
    if let Some(Value::Array(children)) = node.get("children") {
        for child in children {
            node_paths(child, path, paths);
        }
    }
    path.pop();
}

fn drop_node_index(node: &mut Value, paths: &[(Value, Value)]) {
    if let Value::Object(node) = node {
        node.remove("index");
        if let Some(redirect) = node.get_mut("redirect")
            && let Some((_, path)) = paths.iter().find(|(index, _)| index == redirect)
        {
            *redirect = path.clone();
        }
        if let Some(Value::Array(children)) = node.get_mut("children") {
            children
                .iter_mut()
                .for_each(|child| drop_node_index(child, paths));
        }
    }
}
