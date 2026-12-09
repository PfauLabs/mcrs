use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_predicate::SmokeTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::bake_report::BakeReport;
use crate::condition_baker::{CHAIN_LIMIT, ConditionBaker};
use crate::condition_file::{ConditionFile, FloatProviderFile, IntProviderFile};
use crate::condition_problem::ConditionProblem;
use crate::context_params::ContextParams;
use crate::entry_kind::EntryKind;
use crate::loot_registries_missing::LootRegistriesMissing;
use crate::member_kind::MemberKind;
use crate::named_entries::{Named, NamedEntries, Reach};
use crate::named_source::Dependency;
use crate::node::{FloatNode, IntNode, Test};

struct Link<'r> {
    name: &'r ResourceLocationBuf,
    kind: EntryKind,
    reach: Reach,
    dependencies: Vec<Dependency>,
}

#[derive(Clone, Copy)]
struct Offsets {
    floats: usize,
    predicates: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    New,
    Open,
    Done,
}

#[derive(Clone, Copy)]
enum Outcome {
    Sound(Reach),
    Faulty { below: usize },
}

impl Outcome {
    fn reach(self) -> Reach {
        match self {
            Outcome::Sound(reach) => reach,
            Outcome::Faulty { below } => Reach {
                below,
                ..Reach::default()
            },
        }
    }
}

struct Frame {
    node: usize,
    next: usize,
}

pub fn bake_named_entries(
    definitions: &BlockDefinitions,
    registries: &Registries,
    items: ItemTable,
) -> Result<(NamedEntries, Vec<NamedIssue>), LootRegistriesMissing> {
    let smoke = SmokeTable::bake(registries, definitions);
    let mut issues = Vec::new();
    let mut baker = ConditionBaker::recording(definitions, registries, items, smoke.as_ref())?;
    let int_files = LootRegistriesMissing::require::<IntProviderFile>(registries)?;
    let float_files = LootRegistriesMissing::require::<FloatProviderFile>(registries)?;
    let predicate_files = LootRegistriesMissing::require::<ConditionFile>(registries)?;
    let mut links = Vec::new();
    let mut ints = Vec::new();
    for (_, name, file) in int_files.iter() {
        let baked = baker.int_provider(file);
        let node = baked.value.0;
        links.push(link(
            &mut baker,
            name,
            EntryKind::Int,
            node.reads(),
            baked.report,
            &mut issues,
        ));
        ints.push(node);
    }
    let mut floats = Vec::new();
    for (_, name, file) in float_files.iter() {
        let baked = baker.float_provider(file);
        let node = baked.value.0;
        links.push(link(
            &mut baker,
            name,
            EntryKind::Float,
            node.reads(),
            baked.report,
            &mut issues,
        ));
        floats.push(node);
    }
    let mut predicates = Vec::new();
    for (_, name, file) in predicate_files.iter() {
        let baked = baker.condition(file);
        let node = baked.value.0;
        links.push(link(
            &mut baker,
            name,
            EntryKind::Predicate,
            node.reads(),
            baked.report,
            &mut issues,
        ));
        predicates.push(node);
    }
    let offsets = Offsets {
        floats: ints.len(),
        predicates: ints.len() + floats.len(),
    };
    let reaches = check(&links, offsets, &mut issues);
    let (int_reaches, rest) = reaches.split_at(offsets.floats.min(reaches.len()));
    let (float_reaches, predicate_reaches) = rest.split_at(floats.len().min(rest.len()));
    let entries = NamedEntries {
        ints: named(ints, int_reaches, || IntNode::Fault),
        floats: named(floats, float_reaches, || FloatNode::Fault),
        predicates: named(predicates, predicate_reaches, || Test::Never),
        smoke,
        items,
    };
    Ok((entries, issues))
}

fn link<'r>(
    baker: &mut ConditionBaker<'_>,
    name: &'r ResourceLocationBuf,
    kind: EntryKind,
    reads: ContextParams,
    report: BakeReport,
    issues: &mut Vec<NamedIssue>,
) -> Link<'r> {
    issues.extend(report.problems.into_iter().map(|problem| NamedIssue {
        entry: name.clone(),
        kind: kind.member(),
        problem,
    }));
    Link {
        name,
        kind,
        reach: Reach {
            reads,
            below: report.longest_chain,
        },
        dependencies: baker.take_dependencies(),
    }
}

fn named<N>(nodes: Vec<N>, outcomes: &[Outcome], fault: fn() -> N) -> Box<[Named<N>]> {
    nodes
        .into_iter()
        .zip(outcomes)
        .map(|(node, outcome)| Named {
            node: match outcome {
                Outcome::Sound(_) => node,
                Outcome::Faulty { .. } => fault(),
            },
            reach: outcome.reach(),
        })
        .collect()
}

fn check(links: &[Link<'_>], offsets: Offsets, issues: &mut Vec<NamedIssue>) -> Vec<Outcome> {
    let mut marks = vec![Mark::New; links.len()];
    let mut cut = vec![false; links.len()];
    let mut outcomes = vec![Outcome::Faulty { below: 0 }; links.len()];
    let mut stack: Vec<Frame> = Vec::new();
    for root in 0..links.len() {
        if marks.get(root) != Some(&Mark::New) {
            continue;
        }
        set(&mut marks, root, Mark::Open);
        stack.push(Frame {
            node: root,
            next: 0,
        });
        while let Some(frame) = stack.last_mut() {
            let node = frame.node;
            let Some(link) = links.get(node) else {
                stack.pop();
                continue;
            };
            let Some(dependency) = link.dependencies.get(frame.next) else {
                let reach = extent(link, &outcomes, offsets);
                let outcome = match cut.get(node) {
                    Some(false) => limit(link, reach, issues),
                    _ => Outcome::Faulty { below: reach.below },
                };
                set(&mut outcomes, node, outcome);
                set(&mut marks, node, Mark::Done);
                stack.pop();
                continue;
            };
            frame.next += 1;
            let target = graph_index(dependency, offsets);
            match marks.get(target) {
                Some(Mark::New) => {
                    set(&mut marks, target, Mark::Open);
                    stack.push(Frame {
                        node: target,
                        next: 0,
                    });
                }
                Some(Mark::Open) => {
                    let start = stack.iter().position(|frame| frame.node == target);
                    let members: Vec<usize> = stack
                        .get(start.unwrap_or(0)..)
                        .unwrap_or_default()
                        .iter()
                        .map(|frame| frame.node)
                        .collect();
                    cut_cycle(links, &members, &mut cut, issues);
                }
                Some(Mark::Done) | None => {}
            }
        }
    }
    outcomes
}

fn cut_cycle(
    links: &[Link<'_>],
    members: &[usize],
    cut: &mut [bool],
    issues: &mut Vec<NamedIssue>,
) {
    for (position, &member) in members.iter().enumerate() {
        let Some(link) = links.get(member) else {
            continue;
        };
        if cut.get(member) != Some(&false) {
            continue;
        }
        set(cut, member, true);
        let (before, after) = members.split_at(position);
        let path: Vec<&str> = after
            .iter()
            .chain(before)
            .chain([&member])
            .filter_map(|node| links.get(*node))
            .map(|link| link.name.as_str())
            .collect();
        issues.push(NamedIssue {
            entry: link.name.clone(),
            kind: link.kind.member(),
            problem: ConditionProblem::Cycle(path.join(" > ")),
        });
    }
}

fn extent(link: &Link<'_>, outcomes: &[Outcome], offsets: Offsets) -> Reach {
    let mut reach = link.reach;
    for dependency in &link.dependencies {
        let target = outcomes
            .get(graph_index(dependency, offsets))
            .map_or_else(Reach::default, |outcome| outcome.reach());
        reach.reads = reach.reads.union(target.reads);
        reach.below = reach
            .below
            .max(dependency.steps.saturating_add(target.below));
    }
    reach
}

fn limit(link: &Link<'_>, reach: Reach, issues: &mut Vec<NamedIssue>) -> Outcome {
    if reach.below >= CHAIN_LIMIT {
        issues.push(NamedIssue {
            entry: link.name.clone(),
            kind: link.kind.member(),
            problem: ConditionProblem::ChainTooLong(link.name.to_string()),
        });
        return Outcome::Faulty { below: reach.below };
    }
    Outcome::Sound(reach)
}

fn graph_index(dependency: &Dependency, offsets: Offsets) -> usize {
    match dependency.kind {
        EntryKind::Int => dependency.index,
        EntryKind::Float => offsets.floats.saturating_add(dependency.index),
        EntryKind::Predicate => offsets.predicates.saturating_add(dependency.index),
    }
}

fn set<T>(values: &mut [T], index: usize, value: T) {
    if let Some(place) = values.get_mut(index) {
        *place = value;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedIssue {
    pub entry: ResourceLocationBuf,
    pub kind: MemberKind,
    pub problem: ConditionProblem,
}
