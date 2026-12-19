use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_entity_key::WriterKey;

use crate::DamageRequest;
use crate::HitTarget;
use crate::crowd_count::{Crowd, CrowdCount, CrowdMember};

#[derive(Resource, Clone, Debug, Default)]
pub struct PendingHits {
    requests: Vec<DamageRequest>,
    pub(crate) members: Vec<CrowdMember>,
    next_sequence: u32,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct CommandHits(pub PendingHits);

impl PendingHits {
    pub fn push(
        &mut self,
        target: HitTarget,
        writer: WriterKey,
        tick: u64,
        hit: Hit,
        crowd: Option<Crowd<'_>>,
    ) {
        let crowd = crowd.map(|crowd| {
            let start = self.members.len();
            self.members.extend_from_slice(crowd.members);
            CrowdCount {
                start,
                end: self.members.len(),
                candidates: crowd.candidates,
                free: crowd.free,
                limit: crowd.limit,
            }
        });
        let sequence = self.next_sequence;
        self.next_sequence = sequence.saturating_add(1);
        self.requests.push(DamageRequest {
            target,
            hit,
            writer,
            tick,
            sequence,
            crowd,
        });
    }

    #[must_use]
    pub fn requests(&self) -> &[DamageRequest] {
        &self.requests
    }

    pub fn retain(&mut self, keep: impl FnMut(&DamageRequest) -> bool) {
        self.requests.retain(keep);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.requests.clear();
        self.members.clear();
        self.next_sequence = 0;
    }
}

pub(crate) fn has_pending_hits(pending: Res<PendingHits>) -> bool {
    !pending.is_empty()
}

pub(crate) fn has_command_hits(hits: Res<CommandHits>) -> bool {
    !hits.0.is_empty()
}
