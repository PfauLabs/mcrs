use std::any::TypeId;
use std::sync::mpsc::Sender;

use anyhow::{Context, Result, anyhow};
use bevy_app::{App, Plugin};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::graph::{DiGraph, Direction};
use bevy_ecs::schedule::{
    ApplyDeferred, FlattenedDependencies, InternedScheduleLabel, InternedSystemSet, NodeId,
    ScheduleBuildError, ScheduleBuildPass, ScheduleGraph, Schedules, SystemKey, SystemSet,
    SystemSetKey,
};
use bevy_ecs::system::System;
use bevy_ecs::world::World;
use bevy_platform::hash::FixedHasher;
use indexmap::IndexSet;

#[derive(Debug)]
pub(crate) struct CapturedSystem {
    pub(crate) name: String,
    pub(crate) groups: Vec<usize>,
    pub(crate) sync_point: bool,
    pub(crate) exclusive: bool,
    pub(crate) deferred: bool,
    pub(crate) run_conditions: usize,
}

#[derive(Resource, Debug)]
pub(crate) struct CapturedSchedule {
    pub(crate) systems: Vec<CapturedSystem>,
    pub(crate) order: Vec<(usize, usize)>,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Rebuild;

#[derive(Debug)]
struct CapturePass {
    groups: Vec<InternedSystemSet>,
}

impl ScheduleBuildPass for CapturePass {
    type EdgeOptions = ();

    fn add_dependency(&mut self, _from: NodeId, _to: NodeId, _options: Option<&()>) {}

    fn collapse_set(
        &mut self,
        _set: SystemSetKey,
        _systems: &IndexSet<SystemKey, FixedHasher>,
        _flattening: &DiGraph<NodeId>,
    ) -> impl Iterator<Item = (NodeId, NodeId)> {
        std::iter::empty()
    }

    fn build(
        &mut self,
        world: &mut World,
        graph: &mut ScheduleGraph,
        mut flattened: FlattenedDependencies<'_>,
    ) -> Result<(), ScheduleBuildError> {
        let (sorted, dependencies) = flattened
            .toposort_and_graph()
            .map_err(ScheduleBuildError::FlatDependencySort)?;
        world.insert_resource(captured(graph, sorted, dependencies, &self.groups));
        Ok(())
    }
}

fn ancestor_sets(graph: &ScheduleGraph, node: NodeId) -> Vec<SystemSetKey> {
    let mut found = Vec::new();
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        for (parent, _) in graph
            .hierarchy()
            .graph()
            .edges_directed(node, Direction::Incoming)
        {
            if let NodeId::Set(key) = parent
                && !found.contains(&key)
            {
                found.push(key);
                pending.push(parent);
            }
        }
    }
    found
}

fn node(
    graph: &ScheduleGraph,
    key: SystemKey,
    groups: &[Option<SystemSetKey>],
) -> Option<CapturedSystem> {
    let system = graph.systems.get(key)?;
    let sync_point = system.system_type() == TypeId::of::<ApplyDeferred>();
    let ancestors = ancestor_sets(graph, NodeId::System(key));
    let run_conditions = graph.systems.get_conditions(key).map_or(0, <[_]>::len)
        + ancestors
            .iter()
            .filter_map(|&set| graph.system_sets.get_conditions(set))
            .map(<[_]>::len)
            .sum::<usize>();
    Some(CapturedSystem {
        name: system.name().to_string(),
        groups: groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.is_some_and(|group| ancestors.contains(&group)))
            .map(|(index, _)| index)
            .collect(),
        sync_point,
        exclusive: sync_point || system.access().is_exclusive(),
        deferred: system.has_deferred(),
        run_conditions,
    })
}

fn captured(
    graph: &ScheduleGraph,
    sorted: &[SystemKey],
    dependencies: &DiGraph<SystemKey>,
    groups: &[InternedSystemSet],
) -> CapturedSchedule {
    let groups: Vec<Option<SystemSetKey>> = groups
        .iter()
        .map(|&group| graph.system_sets.get_key(group))
        .collect();
    let (keys, systems): (Vec<SystemKey>, Vec<CapturedSystem>) = sorted
        .iter()
        .filter_map(|&key| Some((key, node(graph, key, &groups)?)))
        .unzip();
    let index = |key: SystemKey| keys.iter().position(|&known| known == key);
    let order = dependencies
        .all_edges()
        .filter_map(|(from, to)| Some((index(from)?, index(to)?)))
        .collect();
    CapturedSchedule { systems, order }
}

pub(crate) type SentSchedules = Result<Vec<(String, CapturedSchedule)>>;

#[derive(Clone)]
pub(crate) struct CaptureSchedules {
    pub(crate) groups: Vec<InternedSystemSet>,
    pub(crate) sender: Sender<SentSchedules>,
}

impl Plugin for CaptureSchedules {
    fn build(&self, _app: &mut App) {}

    fn cleanup(&self, app: &mut App) {
        if self
            .sender
            .send(capture_schedules(app.world_mut(), &self.groups))
            .is_err()
        {
            tracing::error!("nobody waits for the schedules of the dimension");
        }
    }
}

fn capture_schedules(world: &mut World, groups: &[InternedSystemSet]) -> SentSchedules {
    let labels: Vec<InternedScheduleLabel> = world
        .resource::<Schedules>()
        .iter()
        .map(|(_, schedule)| schedule.label())
        .collect();
    labels
        .into_iter()
        .map(|label| {
            Ok((
                format!("{label:?}"),
                capture_schedule(world, label, groups)?,
            ))
        })
        .collect()
}

fn capture_schedule(
    world: &mut World,
    label: InternedScheduleLabel,
    groups: &[InternedSystemSet],
) -> Result<CapturedSchedule> {
    world.try_schedule_scope(label, |world, schedule| {
        schedule.add_build_pass(CapturePass {
            groups: groups.to_vec(),
        });
        schedule.configure_sets(Rebuild);
        let built = schedule
            .initialize(world)
            .map(drop)
            .map_err(|error| anyhow!("{label:?}: {}", error.to_string(schedule.graph(), world)));
        schedule.remove_build_pass::<CapturePass>();
        built?;
        world
            .remove_resource::<CapturedSchedule>()
            .with_context(|| format!("{label:?}: the schedule was not built"))
    })?
}
