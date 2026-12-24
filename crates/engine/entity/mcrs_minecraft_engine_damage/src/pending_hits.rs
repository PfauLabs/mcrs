use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_entity_key::{EntityUuid, WriterKey};

use crate::DamageRequest;
use crate::HitKey;
use crate::HitTarget;
use crate::crowd_count::{Crowd, CrowdCount, CrowdMember};
use crate::damage_request::HitList;

#[derive(Resource, Clone, Debug, Default)]
pub struct PendingHits {
    requests: Vec<DamageRequest>,
    members: Vec<CrowdMember>,
    next_sequence: u64,
    list: HitList,
}

#[derive(Resource, Clone, Debug)]
pub struct CommandHits(pub(crate) PendingHits);

impl Default for CommandHits {
    fn default() -> Self {
        Self(PendingHits {
            list: HitList::Command,
            ..PendingHits::default()
        })
    }
}

impl CommandHits {
    pub fn push(&mut self, target: HitTarget, writer: WriterKey, hit: Hit) -> HitKey {
        self.0.push(target, writer, hit, None)
    }
}

impl PendingHits {
    pub fn push(
        &mut self,
        target: HitTarget,
        writer: WriterKey,
        hit: Hit,
        crowd: Option<Crowd<'_>>,
    ) -> HitKey {
        let crowd = crowd.map(|crowd| {
            let start = self.members.len();
            self.members.extend_from_slice(crowd.members);
            CrowdCount {
                members: start..self.members.len(),
                counts: crowd.counts,
                limit: crowd.limit,
            }
        });
        self.enqueue(target, writer, hit, None, crowd)
    }

    #[must_use]
    pub fn push_follow_up(
        &mut self,
        primary: HitKey,
        target: HitTarget,
        hit: Hit,
    ) -> Option<HitKey> {
        self.request(primary)
            .filter(|request| request.follows.is_none())?;
        Some(self.enqueue(target, primary.writer, hit, Some(primary), None))
    }

    fn enqueue(
        &mut self,
        target: HitTarget,
        writer: WriterKey,
        hit: Hit,
        follows: Option<HitKey>,
        crowd: Option<CrowdCount>,
    ) -> HitKey {
        let key = HitKey {
            list: self.list,
            writer,
            sequence: self.next_sequence,
        };
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.requests.push(DamageRequest {
            target,
            hit,
            key,
            follows,
            crowd,
        });
        key
    }

    pub(crate) fn primary_of<'a>(
        &'a self,
        request: &'a DamageRequest,
    ) -> Option<&'a DamageRequest> {
        match request.follows {
            Some(primary) => self.request(primary),
            None => Some(request),
        }
    }

    fn request(&self, key: HitKey) -> Option<&DamageRequest> {
        let index = self
            .requests
            .binary_search_by_key(&key.sequence, |request| request.key.sequence)
            .ok()?;
        self.requests
            .get(index)
            .filter(|request| request.key == key)
    }

    #[must_use]
    pub fn requests(&self) -> &[DamageRequest] {
        &self.requests
    }

    pub fn retain(&mut self, keep: impl FnMut(&DamageRequest) -> bool) {
        self.requests.retain(keep);
    }

    pub fn map_amounts(&mut self, mut amount: impl FnMut(&DamageRequest) -> f32) {
        for request in &mut self.requests {
            let changed = amount(request);
            if changed.is_finite() {
                request.hit.amount = changed;
            }
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    pub(crate) fn spared_by_crowd(&self, request: &DamageRequest, dead: &[EntityUuid]) -> bool {
        request
            .crowd
            .as_ref()
            .is_some_and(|crowd| !crowd.overcrowded(request.target.key, &self.members, dead))
    }

    pub(crate) fn clear(&mut self) {
        self.requests.clear();
        self.members.clear();
    }
}

pub(crate) fn has_pending_hits(pending: Res<PendingHits>) -> bool {
    !pending.is_empty()
}

pub(crate) fn has_command_hits(hits: Res<CommandHits>) -> bool {
    !hits.0.is_empty()
}
