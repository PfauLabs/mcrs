use std::fmt::Write;

use crate::{Action, MenuEvent, MenuPacket, Scenario, StepTrace, Trace, TreeNode, TreeNodeKind};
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
    vanilla: &Trace,
    known: &KnownDifferences,
    mcrs: &Trace,
) -> anyhow::Result<String> {
    let mut text = String::new();
    for (index, id) in known.ids().enumerate() {
        if known.ids().take(index).any(|earlier| earlier == id) {
            writeln!(text, "the step {id} has two known differences")?;
        }
        if !vanilla.steps.iter().any(|step| step.id == id) {
            writeln!(
                text,
                "the known difference {id} names no step of the vanilla trace"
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
        let expected = serde_json::to_string(&Compared::of(expected))?;
        let found = serde_json::to_string(&Compared::of(found))?;
        if expected != found {
            writeln!(
                text,
                "step {}\n  {origin}: {expected}\n  mcrs: {found}",
                reference.id
            )?;
        }
    }
    Ok(text)
}

#[derive(Serialize)]
struct Compared<'a> {
    #[serde(flatten)]
    step: StepTrace,
    #[serde(skip_serializing_if = "Option::is_none")]
    command_trees: Option<Vec<TreeShape<'a>>>,
}

#[derive(Serialize)]
struct TreeShape<'a> {
    client: &'a str,
    roots: Vec<NodeShape<'a>>,
}

#[derive(Serialize)]
struct NodeShape<'a> {
    #[serde(flatten)]
    kind: &'a TreeNodeKind,
    executable: bool,
    restricted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    redirect: Option<Redirect<'a>>,
    children: Vec<NodeShape<'a>>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Redirect<'a> {
    Path(Vec<&'a str>),
    Index(i32),
}

impl<'a> Compared<'a> {
    fn of(step: &'a StepTrace) -> Self {
        let trees = step.command_trees.as_ref().map(|trees| {
            trees
                .iter()
                .map(|tree| {
                    let mut paths = Vec::new();
                    for root in &tree.roots {
                        node_paths(root, &mut Vec::new(), &mut paths);
                    }
                    TreeShape {
                        client: &tree.client,
                        roots: tree.roots.iter().map(|root| shape(root, &paths)).collect(),
                    }
                })
                .collect()
        });
        Self {
            step: StepTrace {
                command_trees: None,
                inventory: step.inventory.as_deref().map(menu_events),
                ..step.clone()
            },
            command_trees: trees,
        }
    }
}

const INVENTORY_MENU: i32 = 0;
const CRAFT_RESULT: i16 = 0;

fn menu_events(events: &[MenuEvent]) -> Vec<MenuEvent> {
    let mut compared: Vec<MenuEvent> = events
        .iter()
        .filter(|event| !is_craft_result(&event.packet))
        .cloned()
        .map(|mut event| {
            match &mut event.packet {
                MenuPacket::ContainerSetSlot { state_id, .. } => *state_id = 0,
                MenuPacket::ContainerSetContent {
                    container,
                    state_id,
                    slots,
                    ..
                } => {
                    *state_id = 0;
                    if *container == INVENTORY_MENU
                        && let Some(result) = slots.first_mut()
                    {
                        *result = None;
                    }
                }
                _ => {}
            }
            event
        })
        .collect();
    for run in compared.chunk_by_mut(|left, right| is_set_slot(left) && is_set_slot(right)) {
        run.sort_by(|left, right| slot_key(left).cmp(&slot_key(right)));
    }
    compared
}

fn is_craft_result(packet: &MenuPacket) -> bool {
    matches!(
        packet,
        MenuPacket::ContainerSetSlot {
            container: INVENTORY_MENU,
            slot: CRAFT_RESULT,
            ..
        }
    )
}

fn slot_key(event: &MenuEvent) -> (&str, i32, i16) {
    match event.packet {
        MenuPacket::ContainerSetSlot {
            container, slot, ..
        } => (&event.client, container, slot),
        _ => (&event.client, 0, 0),
    }
}

fn is_set_slot(event: &MenuEvent) -> bool {
    matches!(event.packet, MenuPacket::ContainerSetSlot { .. })
}

fn node_name(node: &TreeNode) -> Option<&str> {
    match &node.kind {
        TreeNodeKind::Root => None,
        TreeNodeKind::Literal { name } | TreeNodeKind::Argument { name, .. } => Some(name),
    }
}

fn node_paths<'a>(
    node: &'a TreeNode,
    path: &mut Vec<&'a str>,
    paths: &mut Vec<(i32, Vec<&'a str>)>,
) {
    let Some(name) = node_name(node) else {
        return;
    };
    path.push(name);
    paths.push((node.index, path.clone()));
    for child in &node.children {
        node_paths(child, path, paths);
    }
    path.pop();
}

fn shape<'a>(node: &'a TreeNode, paths: &[(i32, Vec<&'a str>)]) -> NodeShape<'a> {
    NodeShape {
        kind: &node.kind,
        executable: node.executable,
        restricted: node.restricted,
        redirect: node.redirect.map(|redirect| {
            paths
                .iter()
                .find(|(index, _)| *index == redirect)
                .map_or(Redirect::Index(redirect), |(_, path)| {
                    Redirect::Path(path.clone())
                })
        }),
        children: node
            .children
            .iter()
            .map(|child| shape(child, paths))
            .collect(),
    }
}
