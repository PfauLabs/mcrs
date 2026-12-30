use std::collections::BTreeMap;

use bevy_ecs::schedule::{InternedSystemSet, SystemSet};
use bevy_utils::prelude::DebugName;
use fixedbitset::FixedBitSet;
use mcrs_minecraft_engine_tick::TickSet;

use crate::capture::CapturedSchedule;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    DomainInput,
    ClientInput,
    Decide,
    Simulate,
    WorldWrite,
    Project,
    Output,
}

const PHASES: [Phase; 7] = [
    Phase::DomainInput,
    Phase::ClientInput,
    Phase::Decide,
    Phase::Simulate,
    Phase::WorldWrite,
    Phase::Project,
    Phase::Output,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    In(Phase),
    Between(Phase, Phase),
    Before(Phase),
    After(Phase),
    Unordered,
}

impl Place {
    pub(crate) fn name(self) -> String {
        match self {
            Self::In(phase) => format!("{phase:?}"),
            Self::Between(from, to) => format!("between {from:?} and {to:?}"),
            Self::Before(phase) => format!("before {phase:?}"),
            Self::After(phase) => format!("after {phase:?}"),
            Self::Unordered => "NoPhase".to_owned(),
        }
    }

    fn position(self) -> (usize, usize) {
        match self {
            Self::Before(to) => (2 * to as usize, 0),
            Self::In(phase) => (2 * phase as usize + 1, 0),
            Self::Between(from, to) => (2 * from as usize + 2, to as usize),
            Self::After(from) => (2 * from as usize + 2, PHASES.len()),
            Self::Unordered => (2 * PHASES.len() + 1, 0),
        }
    }
}

struct PhaseOrder {
    phases: Vec<(Phase, FixedBitSet)>,
}

impl PhaseOrder {
    fn new(declared: &[Option<Phase>]) -> Self {
        let phases = PHASES
            .into_iter()
            .map(|phase| {
                let mut members = FixedBitSet::with_capacity(declared.len());
                members.extend(
                    declared
                        .iter()
                        .enumerate()
                        .filter(|&(_, &declared)| declared == Some(phase))
                        .map(|(node, _)| node),
                );
                (phase, members)
            })
            .filter(|(_, members)| !members.is_clear())
            .collect();
        Self { phases }
    }

    fn place(&self, before: &FixedBitSet, after: &FixedBitSet) -> Place {
        if let Some((phase, _)) = self
            .phases
            .iter()
            .find(|(_, members)| !members.is_disjoint(before) && !members.is_disjoint(after))
        {
            return Place::In(*phase);
        }
        let from = self
            .phases
            .iter()
            .rfind(|(_, members)| members.is_subset(before));
        let to = self
            .phases
            .iter()
            .find(|(_, members)| members.is_subset(after));
        match (from, to) {
            (Some((from, _)), Some((to, _))) => Place::Between(*from, *to),
            (None, Some((to, _))) => Place::Before(*to),
            (Some((from, _)), None) => Place::After(*from),
            (None, None) => Place::Unordered,
        }
    }
}

pub(crate) fn phase_sets() -> [InternedSystemSet; 7] {
    [
        TickSet::DomainInput.intern(),
        TickSet::ClientInput.intern(),
        TickSet::Decide.intern(),
        TickSet::Simulate.intern(),
        TickSet::WorldWrite.intern(),
        TickSet::Project.intern(),
        TickSet::Output.intern(),
    ]
}

pub(crate) struct System {
    pub(crate) label: String,
    pub(crate) full_name: String,
    pub(crate) krate: String,
    pub(crate) place: Place,
    pub(crate) sync_point: bool,
    pub(crate) exclusive: bool,
    pub(crate) run_conditions: usize,
    deferred: bool,
    after: FixedBitSet,
    related: FixedBitSet,
}

pub(crate) struct ScheduleModel {
    pub(crate) name: String,
    systems: Vec<System>,
    pub(crate) hazards: Vec<(usize, usize)>,
}

fn crate_of(name: &str) -> String {
    let name = name.strip_prefix("Pipe(").unwrap_or(name);
    let path = name.split(['<', ',', '(']).next().unwrap_or(name);
    path.split("::").next().unwrap_or(path).to_owned()
}

fn closure(count: usize, order: &[(usize, usize)]) -> Vec<FixedBitSet> {
    let mut direct = vec![Vec::new(); count];
    for &(from, to) in order {
        if let Some(direct) = direct.get_mut(from) {
            direct.push(to);
        }
    }
    let mut after = vec![FixedBitSet::with_capacity(count); count];
    for node in (0..count).rev() {
        let mut reached = FixedBitSet::with_capacity(count);
        for &next in direct.get(node).into_iter().flatten() {
            reached.insert(next);
            if let Some(beyond) = after.get(next) {
                reached.union_with(beyond);
            }
        }
        if let Some(slot) = after.get_mut(node) {
            *slot = reached;
        }
    }
    after
}

fn hazards(systems: &[System]) -> Vec<(usize, usize)> {
    let sync_points: Vec<(usize, &System)> = systems
        .iter()
        .enumerate()
        .filter(|(_, system)| system.sync_point)
        .collect();
    let seen_in_time = |writer: usize, reader: &System| {
        sync_points
            .iter()
            .any(|&(node, sync)| !sync.after.contains(writer) && !reader.after.contains(node))
    };
    let mut hazards = Vec::new();
    for (first, a) in systems.iter().enumerate() {
        for (second, b) in systems.iter().enumerate().skip(first + 1) {
            if !a.sync_point
                && !b.sync_point
                && !a.after.contains(second)
                && (a.deferred && seen_in_time(first, b) || b.deferred && seen_in_time(second, a))
            {
                hazards.push((first, second));
            }
        }
    }
    hazards
}

impl ScheduleModel {
    pub(crate) fn new(name: String, captured: CapturedSchedule) -> Self {
        let count = captured.systems.len();
        let after = closure(count, &captured.order);
        let mut before = vec![FixedBitSet::with_capacity(count); count];
        for (from, reached) in after.iter().enumerate() {
            for to in reached.ones() {
                if let Some(before) = before.get_mut(to) {
                    before.insert(from);
                }
            }
        }
        let declared: Vec<Option<Phase>> = captured
            .systems
            .iter()
            .map(|system| PHASES.get(*system.groups.first()?).copied())
            .collect();
        let phases = PhaseOrder::new(&declared);
        let places: Vec<Place> = declared
            .into_iter()
            .zip(before.iter().zip(&after))
            .map(|(declared, (before, after))| {
                declared.map_or_else(|| phases.place(before, after), Place::In)
            })
            .collect();
        let mut related = before;
        for (reached, related) in after.iter().zip(&mut related) {
            related.union_with(reached);
        }
        let mut sync_number = 0;
        let systems: Vec<System> = captured
            .systems
            .into_iter()
            .zip(places)
            .zip(after.into_iter().zip(related))
            .map(|((system, place), (after, related))| {
                let label = if system.sync_point {
                    sync_number += 1;
                    format!("apply_deferred #{sync_number}")
                } else {
                    DebugName::owned(system.name.clone())
                        .shortname()
                        .to_string()
                };
                System {
                    label,
                    krate: crate_of(&system.name),
                    full_name: system.name,
                    place,
                    sync_point: system.sync_point,
                    exclusive: system.exclusive,
                    run_conditions: system.run_conditions,
                    deferred: system.deferred,
                    after,
                    related,
                }
            })
            .collect();
        Self {
            name,
            hazards: hazards(&systems),
            systems,
        }
    }

    pub(crate) fn systems(&self) -> &[System] {
        &self.systems
    }

    pub(crate) fn system(&self, node: usize) -> Option<&System> {
        self.systems.get(node)
    }

    pub(crate) fn places(&self) -> Vec<Place> {
        let mut places: Vec<Place> = self.systems.iter().map(|system| system.place).collect();
        places.sort_by_key(|place| place.position());
        places.dedup();
        places
    }

    pub(crate) fn members(&self, place: Place, crate_filter: Option<&str>) -> Vec<usize> {
        self.systems
            .iter()
            .enumerate()
            .filter(|(_, system)| {
                system.place == place && crate_filter.is_none_or(|text| system.krate.contains(text))
            })
            .map(|(node, _)| node)
            .collect()
    }

    pub(crate) fn reduced_edges(&self, members: &[usize]) -> Vec<(usize, usize)> {
        let mut inside = FixedBitSet::with_capacity(self.systems.len());
        inside.extend(members.iter().copied());
        let mut edges = Vec::new();
        for &from in members {
            let Some(system) = self.system(from) else {
                continue;
            };
            let mut reached = system.after.clone();
            reached.intersect_with(&inside);
            let mut implied = FixedBitSet::with_capacity(self.systems.len());
            for middle in reached.ones().filter_map(|node| self.system(node)) {
                implied.union_with(&middle.after);
            }
            edges.extend(
                reached
                    .ones()
                    .filter(|&to| !implied.contains(to))
                    .map(|to| (from, to)),
            );
        }
        edges
    }

    pub(crate) fn levels(&self, members: &[usize]) -> Vec<Vec<usize>> {
        let edges = self.reduced_edges(members);
        let mut depth = BTreeMap::new();
        for &node in members {
            let deepest_before = edges
                .iter()
                .filter(|&&(_, to)| to == node)
                .filter_map(|(from, _)| depth.get(from))
                .max();
            depth.insert(node, deepest_before.map_or(0, |&before| before + 1));
        }
        let mut levels: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &node in members {
            if let Some(&depth) = depth.get(&node) {
                levels.entry(depth).or_default().push(node);
            }
        }
        for level in levels.values_mut() {
            level.sort_by_key(|&node| {
                self.system(node)
                    .map(|system| (&system.krate, &system.label))
            });
        }
        levels.into_values().collect()
    }

    pub(crate) fn largest_parallel_group(&self, members: &[usize]) -> Vec<usize> {
        let count = self.systems.len();
        let mut candidates = FixedBitSet::with_capacity(count);
        candidates.extend(
            members
                .iter()
                .copied()
                .filter(|&node| self.system(node).is_some_and(|system| !system.exclusive)),
        );
        let mut best = Vec::new();
        self.grow(&mut Vec::new(), candidates, &mut best);
        if best.is_empty() {
            best.extend(
                members
                    .iter()
                    .copied()
                    .find(|&node| self.system(node).is_some_and(|system| !system.sync_point)),
            );
        }
        best
    }

    fn grow(&self, chosen: &mut Vec<usize>, mut candidates: FixedBitSet, best: &mut Vec<usize>) {
        let mut groups: Vec<FixedBitSet> = Vec::new();
        for node in candidates.ones() {
            let Some(system) = self.system(node) else {
                continue;
            };
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group.is_subset(&system.related))
            {
                group.insert(node);
            } else {
                let mut group = FixedBitSet::with_capacity(self.systems.len());
                group.insert(node);
                groups.push(group);
            }
        }
        for (bound, group) in groups.iter().enumerate().rev() {
            for node in group.ones() {
                if chosen.len() + bound < best.len() {
                    return;
                }
                let Some(system) = self.system(node) else {
                    continue;
                };
                chosen.push(node);
                let mut next = candidates.clone();
                next.difference_with(&system.related);
                next.set(node, false);
                if next.is_clear() {
                    if chosen.len() > best.len() {
                        best.clone_from(chosen);
                    }
                } else {
                    self.grow(chosen, next, best);
                }
                chosen.pop();
                candidates.set(node, false);
            }
        }
    }

    pub(crate) fn print_summary(&self) {
        println!(
            "{}: {} systems, {} pairs with no order where one queues commands",
            self.name,
            self.systems.len(),
            self.hazards.len()
        );
        for place in self.places() {
            let members = self.members(place, None);
            let sync_points = members
                .iter()
                .filter(|&&node| self.system(node).is_some_and(|system| system.sync_point))
                .count();
            println!(
                "  {:<34} {:>3} systems, {:>2} sync points, depth {:>2}, largest parallel group {}",
                place.name(),
                members.len() - sync_points,
                sync_points,
                self.levels(&members).len(),
                self.largest_parallel_group(&members).len()
            );
        }
    }
}
