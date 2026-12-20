use core::fmt;
use core::ops::Range;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use glam::DVec3;
use mcrs_minecraft_engine_damage::{CrowdCounts, CrowdMember};
use mcrs_minecraft_entity_key::EntityUuid;

use crate::pass_queue::PassQueue;
use crate::pass_queue::QueueList;

#[derive(Clone, Debug, PartialEq)]
pub struct CrowdCandidate {
    pub entity: Entity,
    pub key: EntityUuid,
    pub position: DVec3,
    pub counts: CrowdCounts,
    members: Range<usize>,
}

#[derive(Default)]
pub(crate) struct CrowdList {
    entries: Vec<CrowdCandidate>,
    members: Vec<CrowdMember>,
}

impl QueueList for CrowdList {
    fn len(&self) -> usize {
        self.entries.len()
    }
}

impl CrowdList {
    pub(crate) fn push(
        &mut self,
        entity: Entity,
        key: EntityUuid,
        position: DVec3,
        counts: CrowdCounts,
        members: impl Iterator<Item = CrowdMember>,
    ) {
        let start = self.members.len();
        self.members.extend(members);
        self.entries.push(CrowdCandidate {
            entity,
            key,
            position,
            counts,
            members: start..self.members.len(),
        });
    }
}

#[derive(Resource, Default)]
pub struct CrowdCandidates {
    queues: PassQueue<CrowdList>,
    sorted: Vec<CrowdCandidate>,
    members: Vec<CrowdMember>,
}

impl CrowdCandidates {
    #[must_use]
    pub fn entries(&self) -> &[CrowdCandidate] {
        &self.sorted
    }

    #[must_use]
    pub fn members(&self, candidate: &CrowdCandidate) -> &[CrowdMember] {
        self.members
            .get(candidate.members.clone())
            .unwrap_or_default()
    }

    pub(crate) fn queues(&self) -> &PassQueue<CrowdList> {
        &self.queues
    }

    pub(crate) fn recount(&mut self) {
        self.queues.recount();
    }

    pub(crate) fn is_queued(&self) -> bool {
        !self.queues.is_empty()
    }

    pub(crate) fn collect(&mut self) {
        let Self {
            queues,
            sorted,
            members,
        } = self;
        sorted.clear();
        members.clear();
        for list in queues.drain_lists() {
            let base = members.len();
            members.append(&mut list.members);
            sorted.extend(list.entries.drain(..).map(|entry| CrowdCandidate {
                members: entry.members.start + base..entry.members.end + base,
                ..entry
            }));
        }
        sorted.sort_unstable_by_key(|candidate| candidate.key);
    }
}

impl fmt::Debug for CrowdCandidates {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CrowdCandidates")
            .field("sorted", &self.sorted)
            .field("members", &self.members)
            .finish_non_exhaustive()
    }
}
